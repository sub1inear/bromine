/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use std::path::Path;

use anyhow::{Context, Result};
use tree_sitter::{Node, Parser, Tree};

use crate::dialect::{Argument, Call, Dialect};
use crate::model::{
    Angle, DriveSide, Item, Length, Marker, MotionKind, Route, Segment, Target, TextRange,
};
use crate::units::delay_seconds;

const FUNCTION_DEFINITION: &str = "function_definition";
const FUNCTION_DECLARATOR: &str = "function_declarator";
const CALL_EXPRESSION: &str = "call_expression";
const FIELD_EXPRESSION: &str = "field_expression";
const EXPRESSION_STATEMENT: &str = "expression_statement";
const DECLARATION: &str = "declaration";
const INIT_DECLARATOR: &str = "init_declarator";
const INITIALIZER_LIST: &str = "initializer_list";
const COMPOUND_LITERAL: &str = "compound_literal_expression";
const USER_DEFINED_LITERAL: &str = "user_defined_literal";
const NUMBER_LITERAL: &str = "number_literal";
const LITERAL_SUFFIX: &str = "literal_suffix";
const UNARY_EXPRESSION: &str = "unary_expression";
const PARENTHESIZED_EXPRESSION: &str = "parenthesized_expression";
const COMMENT: &str = "comment";
const DELAY_FUNCTION: &str = "delay";
const NEGATE: &str = "-";
const PLUS: &str = "+";
const SCOPE: &str = "::";
const MEMBER_ACCESS: &str = ".";
const POINT_TYPE: &str = "Point";
const POSE_TYPE: &str = "Pose";
const TRUE: &str = "true";
const FALSE: &str = "false";
const HEX_PREFIX: &str = "0x";
const BINARY_PREFIX: &str = "0b";
const OCTAL_PREFIX: char = '0';
const HEX_RADIX: u32 = 16;
const BINARY_RADIX: u32 = 2;
const OCTAL_RADIX: u32 = 8;
const DECIMAL_RADIX: u32 = 10;
const INTEGER_SUFFIXES: [char; 3] = ['u', 'l', 'z'];
const FLOAT_SUFFIXES: [char; 2] = ['f', 'l'];
const FLOAT_MARKERS: [char; 2] = ['.', 'e'];
const DIGIT_SEPARATOR: char = '\'';
const NEWLINE: char = '\n';

pub fn parse(source: &str) -> Result<Tree> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_cpp::LANGUAGE.into())
        .context("loading the C++ grammar")?;
    parser
        .parse(source, None)
        .context("the C++ parser gave up on this file")
}

pub fn routes(source: &str, file: &Path, dialect: &Dialect) -> Result<Vec<Route>> {
    let tree = parse(source)?;
    let reader = Reader { source, dialect };
    let mut definitions = Vec::new();
    collect_definitions(tree.root_node(), &mut definitions);
    Ok(definitions
        .into_iter()
        .filter_map(|definition| reader.route(definition, file))
        .collect())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    pub name: String,
    pub brace_on_own_line: bool,
    pub indent: Option<String>,
}

pub fn functions(source: &str) -> Result<Vec<Function>> {
    let tree = parse(source)?;
    let mut definitions = Vec::new();
    collect_definitions(tree.root_node(), &mut definitions);
    Ok(definitions
        .into_iter()
        .filter_map(|definition| function(source, definition))
        .collect())
}

fn collect_definitions<'tree>(node: Node<'tree>, definitions: &mut Vec<Node<'tree>>) {
    if node.kind() == FUNCTION_DEFINITION {
        definitions.push(node);
        return;
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        collect_definitions(child, definitions);
    }
}

pub(crate) fn line_indent(source: &str, offset: usize) -> &str {
    let line_start = source[..offset].rfind(NEWLINE).map_or(0, |index| index + 1);
    let line = &source[line_start..offset];
    &line[..line.len() - line.trim_start().len()]
}

fn function_name(source: &str, definition: Node) -> Option<String> {
    let mut declarator = definition.child_by_field_name("declarator")?;
    while declarator.kind() != FUNCTION_DECLARATOR {
        declarator = declarator.child_by_field_name("declarator")?;
    }
    let name = declarator.child_by_field_name("declarator")?;
    Some(source[name.byte_range()].to_owned())
}

fn function(source: &str, definition: Node) -> Option<Function> {
    let name = function_name(source, definition)?;
    let body = definition.child_by_field_name("body")?;
    let declarator = definition.child_by_field_name("declarator")?;
    let brace_on_own_line = body.start_position().row > declarator.end_position().row;
    let indent = named_children(body)
        .into_iter()
        .find(|statement| statement.start_position().row > body.start_position().row)
        .map(|statement| line_indent(source, statement.start_byte()).to_owned())
        .filter(|indent| !indent.is_empty());
    Some(Function {
        name,
        brace_on_own_line,
        indent,
    })
}

struct Reader<'a> {
    source: &'a str,
    dialect: &'a Dialect,
}

fn range(node: Node) -> TextRange {
    let start = node.start_position();
    TextRange {
        start: node.start_byte(),
        end: node.end_byte(),
        line: start.row + 1,
        column: start.column + 1,
    }
}

fn named_children(node: Node) -> Vec<Node> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| child.kind() != COMMENT)
        .collect()
}

fn unwrap_parentheses(mut node: Node) -> Node {
    while node.kind() == PARENTHESIZED_EXPRESSION {
        match named_children(node).first() {
            Some(inner) => node = *inner,
            None => break,
        }
    }
    node
}

fn last_name(text: &str) -> &str {
    text.rsplit(SCOPE).next().unwrap_or(text).trim()
}

#[derive(Debug, Default)]
struct Parts {
    x: Option<Length>,
    y: Option<Length>,
    heading: Option<Angle>,
    angle: Option<Angle>,
    distance: Option<Length>,
    braced: Option<Target>,
    side: Option<DriveSide>,
    settings: Option<String>,
    asynchronous: Option<bool>,
}

impl Parts {
    fn target(&mut self) -> Option<Target> {
        if let Some(target) = self.braced.take() {
            return Some(target);
        }
        match (self.x, self.y, self.heading, self.angle, self.distance) {
            (Some(x), Some(y), Some(heading), _, _) => Some(Target::Pose { x, y, heading }),
            (Some(x), Some(y), None, _, _) => Some(Target::Point { x, y }),
            (None, None, None, Some(angle), _) => Some(Target::Angle { angle }),
            (None, None, None, None, Some(distance)) => Some(Target::Distance { distance }),
            _ => None,
        }
    }
}

struct Resolved {
    kind: MotionKind,
    target: Target,
    parts: Parts,
}

impl Reader<'_> {
    fn text(&self, node: Node) -> &str {
        &self.source[node.byte_range()]
    }

    fn route(&self, function: Node, file: &Path) -> Option<Route> {
        let body = function.child_by_field_name("body")?;
        let name = function_name(self.source, function)?;
        let statements = named_children(body);
        let mut items = Vec::new();
        let mut index = 0;
        while let Some(statement) = statements.get(index).copied() {
            index += 1;
            let mut calls = Vec::new();
            self.motion_calls(statement, &mut calls);
            if calls.is_empty() {
                items.push(Item::Marker(Marker {
                    text: self.text(statement).trim().to_owned(),
                    delay: self.delay(statement),
                    range: range(statement),
                }));
                continue;
            }
            let direct = self.direct_call(statement);
            let single = calls.len() == 1;
            for (node, function) in calls {
                let editable = single && direct == Some(node);
                let mut segment = self.segment(statement, node, function, editable);
                if single && segment.asynchronous {
                    let next = statements.get(index).copied();
                    if let Some(wait) =
                        next.filter(|next| self.waits_for(statement, *next, &segment))
                    {
                        segment.wait = Some(range(wait));
                        segment.asynchronous = false;
                        index += 1;
                    }
                }
                items.push(Item::Segment(Box::new(segment)));
            }
        }
        items
            .iter()
            .any(|item| matches!(item, Item::Segment(_)))
            .then(|| Route {
                name,
                file: file.to_path_buf(),
                range: range(function),
                items,
            })
    }

    fn waits_for(&self, statement: Node, next: Node, segment: &Segment) -> bool {
        if !self.source[statement.end_byte()..next.start_byte()]
            .trim()
            .is_empty()
        {
            return false;
        }
        let Some(call) = self.direct_call(next) else {
            return false;
        };
        let Some((receiver, function)) = self.method(call) else {
            return false;
        };
        let no_arguments = call
            .child_by_field_name("arguments")
            .is_some_and(|arguments| named_children(arguments).is_empty());
        no_arguments
            && self.dialect.is_wait(function)
            && self.text(receiver) == segment.receiver
            && next.kind() == EXPRESSION_STATEMENT
    }

    fn delay(&self, statement: Node) -> Option<f64> {
        if statement.kind() != EXPRESSION_STATEMENT {
            return None;
        }
        let call = self.direct_call(statement)?;
        let function = call.child_by_field_name("function")?;
        if last_name(self.text(function)) != DELAY_FUNCTION {
            return None;
        }
        let arguments = named_children(call.child_by_field_name("arguments")?);
        let [argument] = arguments.as_slice() else {
            return None;
        };
        let (value, suffix) = self.literal(*argument)?;
        delay_seconds(value, suffix.as_deref())
    }

    fn method<'tree>(&self, node: Node<'tree>) -> Option<(Node<'tree>, &str)> {
        if node.kind() != CALL_EXPRESSION {
            return None;
        }
        let function = node.child_by_field_name("function")?;
        if function.kind() != FIELD_EXPRESSION {
            return None;
        }
        let receiver = function.child_by_field_name("argument")?;
        let field = function.child_by_field_name("field")?;
        Some((receiver, self.text(field)))
    }

    fn motion_calls<'tree, 'a>(
        &'a self,
        node: Node<'tree>,
        calls: &mut Vec<(Node<'tree>, &'a str)>,
    ) {
        let known = self
            .method(node)
            .filter(|(_, function)| self.dialect.candidates(function).next().is_some());
        if let Some((_, function)) = known {
            calls.push((node, function));
        }
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            self.motion_calls(child, calls);
        }
    }

    fn direct_call<'tree>(&self, statement: Node<'tree>) -> Option<Node<'tree>> {
        let expression = match statement.kind() {
            EXPRESSION_STATEMENT => *named_children(statement).first()?,
            DECLARATION => {
                let declarator = statement.child_by_field_name("declarator")?;
                if declarator.kind() != INIT_DECLARATOR {
                    return None;
                }
                declarator.child_by_field_name("value")?
            }
            _ => return None,
        };
        let expression = unwrap_parentheses(expression);
        (expression.kind() == CALL_EXPRESSION).then_some(expression)
    }

    fn segment(&self, statement: Node, node: Node, function: &str, editable: bool) -> Segment {
        let callee = node.child_by_field_name("function");
        let field_text = |name: &str| {
            callee
                .and_then(|callee| callee.child_by_field_name(name))
                .map(|child| self.text(child).to_owned())
        };
        let receiver = field_text("argument").unwrap_or_default();
        let access = field_text("operator").unwrap_or_else(|| MEMBER_ACCESS.to_owned());
        let arguments = node
            .child_by_field_name("arguments")
            .map(named_children)
            .unwrap_or_default();
        let candidates: Vec<&Call> = self.dialect.candidates(function).collect();
        let resolved = candidates.iter().find_map(|call| {
            self.resolve(call, &arguments)
                .map(|resolved| (*call, resolved))
        });
        let editable = editable && resolved.is_some();
        let (call, target, kind, parts) = match resolved {
            Some((call, resolved)) => (call, Some(resolved.target), resolved.kind, resolved.parts),
            None => {
                let call = candidates[0];
                let mut parts = self.partial(call, &arguments);
                (call, parts.target(), call.kind, parts)
            }
        };
        Segment {
            kind,
            function: call.function.to_owned(),
            receiver,
            access,
            asynchronous: parts.asynchronous.unwrap_or(call.asynchronous),
            editable,
            target,
            side: parts.side,
            settings: parts.settings,
            statement: range(statement),
            wait: None,
            range: range(node),
        }
    }

    fn resolve(&self, call: &Call, arguments: &[Node]) -> Option<Resolved> {
        let mut parts = Parts::default();
        let mut roles = call.arguments.iter();
        for argument in arguments {
            match roles.next()? {
                Argument::Rest => return self.finish(call, parts),
                role => {
                    if !self.argument(&mut parts, *argument, *role) {
                        return None;
                    }
                }
            }
        }
        self.finish(call, parts)
    }

    fn partial(&self, call: &Call, arguments: &[Node]) -> Parts {
        let mut parts = Parts::default();
        for (argument, role) in arguments.iter().zip(call.arguments) {
            if *role == Argument::Rest {
                break;
            }
            self.argument(&mut parts, *argument, *role);
        }
        parts
    }

    fn finish(&self, call: &Call, mut parts: Parts) -> Option<Resolved> {
        let target = parts.target()?;
        let kind = match (&target, call.kind) {
            (Target::Pose { .. }, MotionKind::MoveToPoint) => MotionKind::MoveToPose,
            (_, kind) => kind,
        };
        Some(Resolved {
            kind,
            target,
            parts,
        })
    }

    fn argument(&self, parts: &mut Parts, node: Node, role: Argument) -> bool {
        fn set<T>(slot: &mut Option<T>, value: Option<T>) -> bool {
            let found = value.is_some();
            *slot = value;
            found
        }
        match role {
            Argument::X => set(&mut parts.x, self.length(node)),
            Argument::Y => set(&mut parts.y, self.length(node)),
            Argument::Heading => set(&mut parts.heading, self.angle(node)),
            Argument::Angle => set(&mut parts.angle, self.angle(node)),
            Argument::Distance => set(&mut parts.distance, self.length(node)),
            Argument::Point => set(&mut parts.braced, self.point(node)),
            Argument::Pose => set(&mut parts.braced, self.pose(node)),
            Argument::PointOrPose => set(&mut parts.braced, self.point_or_pose(node)),
            Argument::Odom(_) => {
                let target = self
                    .fields(node, None)
                    .and_then(|fields| fields.first().copied())
                    .and_then(|inner| self.point_or_pose(inner));
                set(&mut parts.braced, target)
            }
            Argument::Side => set(&mut parts.side, self.side(node)),
            Argument::Settings => {
                parts.settings = Some(self.text(node).to_owned());
                true
            }
            Argument::Async => set(&mut parts.asynchronous, self.boolean(node)),
            Argument::Fixed(_) | Argument::Rest => true,
        }
    }

    fn fields<'tree>(
        &self,
        node: Node<'tree>,
        type_name: Option<&str>,
    ) -> Option<Vec<Node<'tree>>> {
        let node = unwrap_parentheses(node);
        let list = match node.kind() {
            INITIALIZER_LIST => node,
            COMPOUND_LITERAL => {
                let kind = node.child_by_field_name("type")?;
                let matches = type_name
                    .is_none_or(|name| last_name(self.text(kind)).eq_ignore_ascii_case(name));
                if !matches {
                    return None;
                }
                node.child_by_field_name("value")?
            }
            _ => return None,
        };
        (list.kind() == INITIALIZER_LIST).then(|| named_children(list))
    }

    fn point_or_pose(&self, node: Node) -> Option<Target> {
        self.pose(node).or_else(|| self.point(node))
    }

    fn point(&self, node: Node) -> Option<Target> {
        let fields = self.fields(node, Some(POINT_TYPE))?;
        let [x, y] = fields.as_slice() else {
            return None;
        };
        Some(Target::Point {
            x: self.length(*x)?,
            y: self.length(*y)?,
        })
    }

    fn pose(&self, node: Node) -> Option<Target> {
        let fields = self.fields(node, Some(POSE_TYPE))?;
        let [x, y, heading] = fields.as_slice() else {
            return None;
        };
        Some(Target::Pose {
            x: self.length(*x)?,
            y: self.length(*y)?,
            heading: self.angle(*heading)?,
        })
    }

    fn number(&self, node: Node) -> Option<f64> {
        let text = self.text(node);
        if let Some(rest) = text.strip_prefix(NEGATE) {
            return self.unsigned_number(rest).map(|value| -value);
        }
        self.unsigned_number(text.strip_prefix(PLUS).unwrap_or(text))
    }

    fn unsigned_number(&self, text: &str) -> Option<f64> {
        let text: String = text
            .chars()
            .filter(|character| *character != DIGIT_SEPARATOR)
            .collect::<String>()
            .to_ascii_lowercase();
        let integer = |digits: &str, radix: u32| {
            u64::from_str_radix(digits.trim_end_matches(INTEGER_SUFFIXES), radix)
                .ok()
                .map(|value| value as f64)
        };
        if let Some(digits) = text.strip_prefix(HEX_PREFIX) {
            return integer(digits, HEX_RADIX);
        }
        if let Some(digits) = text.strip_prefix(BINARY_PREFIX) {
            return integer(digits, BINARY_RADIX);
        }
        if text.contains(FLOAT_MARKERS) {
            return text.trim_end_matches(FLOAT_SUFFIXES).parse().ok();
        }
        if let Some(digits) = text
            .strip_prefix(OCTAL_PREFIX)
            .filter(|rest| !rest.trim_end_matches(INTEGER_SUFFIXES).is_empty())
        {
            return integer(digits, OCTAL_RADIX);
        }
        integer(&text, DECIMAL_RADIX)
    }

    fn literal(&self, node: Node) -> Option<(f64, Option<String>)> {
        let node = unwrap_parentheses(node);
        match node.kind() {
            UNARY_EXPRESSION => {
                let operator = node.child_by_field_name("operator")?;
                if self.text(operator) != NEGATE {
                    return None;
                }
                let (value, suffix) = self.literal(node.child_by_field_name("argument")?)?;
                Some((-value, suffix))
            }
            NUMBER_LITERAL => Some((self.number(node)?, None)),
            USER_DEFINED_LITERAL => {
                let children = named_children(node);
                let number = children
                    .iter()
                    .find(|child| child.kind() == NUMBER_LITERAL)?;
                let suffix = children
                    .iter()
                    .find(|child| child.kind() == LITERAL_SUFFIX)?;
                Some((self.number(*number)?, Some(self.text(*suffix).to_owned())))
            }
            _ => None,
        }
    }

    fn length(&self, node: Node) -> Option<Length> {
        let (value, suffix) = self.literal(node)?;
        self.dialect
            .units
            .length(value, suffix.as_deref(), range(node))
    }

    fn angle(&self, node: Node) -> Option<Angle> {
        let (value, suffix) = self.literal(node)?;
        self.dialect
            .units
            .angle(value, suffix.as_deref(), range(node))
    }

    fn side(&self, node: Node) -> Option<DriveSide> {
        let name = last_name(self.text(node));
        let sides = self.dialect.sides;
        if name == last_name(sides.left) {
            Some(DriveSide::Left)
        } else if name == last_name(sides.right) {
            Some(DriveSide::Right)
        } else {
            None
        }
    }

    fn boolean(&self, node: Node) -> Option<bool> {
        match self.text(unwrap_parentheses(node)) {
            TRUE => Some(true),
            FALSE => Some(false),
            _ => None,
        }
    }
}
