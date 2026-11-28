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
use crate::units;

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
const NEGATE: &str = "-";
const SCOPE: &str = "::";
const MEMBER_ACCESS: &str = ".";
const POINT_TYPE: &str = "Point";
const POSE_TYPE: &str = "Pose";
const LEFT: &str = "Left";
const RIGHT: &str = "Right";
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

impl Reader<'_> {
    fn text(&self, node: Node) -> &str {
        &self.source[node.byte_range()]
    }

    fn route(&self, function: Node, file: &Path) -> Option<Route> {
        let body = function.child_by_field_name("body")?;
        let name = function_name(self.source, function)?;
        let mut items = Vec::new();
        for statement in named_children(body) {
            let mut calls = Vec::new();
            self.motion_calls(statement, &mut calls);
            if calls.is_empty() {
                items.push(Item::Marker(Marker {
                    text: self.text(statement).trim().to_owned(),
                    range: range(statement),
                }));
                continue;
            }
            let direct = self.direct_call(statement);
            let single = calls.len() == 1;
            for (node, call) in calls {
                let editable = single && direct == Some(node);
                items.push(Item::Segment(Box::new(
                    self.segment(statement, node, &call, editable),
                )));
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

    fn motion_calls<'tree>(&self, node: Node<'tree>, calls: &mut Vec<(Node<'tree>, Call)>) {
        if let Some(call) = self.motion_call(node) {
            calls.push((node, call));
        }
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            self.motion_calls(child, calls);
        }
    }

    fn motion_call(&self, node: Node) -> Option<Call> {
        if node.kind() != CALL_EXPRESSION {
            return None;
        }
        let function = node.child_by_field_name("function")?;
        if function.kind() != FIELD_EXPRESSION {
            return None;
        }
        let field = function.child_by_field_name("field")?;
        self.dialect.call(self.text(field)).copied()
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

    fn segment(&self, statement: Node, node: Node, call: &Call, editable: bool) -> Segment {
        let function = node.child_by_field_name("function");
        let field_text = |name: &str| {
            function
                .and_then(|function| function.child_by_field_name(name))
                .map(|child| self.text(child).to_owned())
        };
        let receiver = field_text("argument").unwrap_or_default();
        let access = field_text("operator").unwrap_or_else(|| MEMBER_ACCESS.to_owned());
        let arguments = node
            .child_by_field_name("arguments")
            .map(named_children)
            .unwrap_or_default();
        let mut segment = Segment {
            kind: call.kind,
            function: call.function.to_owned(),
            receiver,
            access,
            asynchronous: call.asynchronous,
            editable,
            target: None,
            side: None,
            settings: None,
            statement: range(statement),
            range: range(node),
        };
        let resolved = arguments.len() <= call.arguments.len()
            && arguments
                .iter()
                .zip(call.arguments)
                .all(|(argument, expected)| self.argument(&mut segment, *argument, *expected))
            && segment.target.is_some();
        if !resolved {
            segment.editable = false;
        }
        segment
    }

    fn argument(&self, segment: &mut Segment, node: Node, expected: Argument) -> bool {
        match expected {
            Argument::Point => self.set_target(segment, self.point(node)),
            Argument::Pose => self.set_target(segment, self.pose(node)),
            Argument::PointOrPose => {
                if let Some(target) = self.pose(node) {
                    segment.kind = MotionKind::MoveToPose;
                    self.set_target(segment, Some(target))
                } else {
                    self.set_target(segment, self.point(node))
                }
            }
            Argument::Angle => {
                let angle = self.angle(node).map(|angle| Target::Angle { angle });
                self.set_target(segment, angle)
            }
            Argument::Side => {
                segment.side = self.side(node);
                segment.side.is_some()
            }
            Argument::Settings => {
                segment.settings = Some(self.text(node).to_owned());
                true
            }
        }
    }

    fn set_target(&self, segment: &mut Segment, target: Option<Target>) -> bool {
        let found = target.is_some();
        segment.target = target;
        found
    }

    fn fields<'tree>(&self, node: Node<'tree>, type_name: &str) -> Option<Vec<Node<'tree>>> {
        let node = unwrap_parentheses(node);
        let list = match node.kind() {
            INITIALIZER_LIST => node,
            COMPOUND_LITERAL => {
                let kind = node.child_by_field_name("type")?;
                let kind = self.text(kind);
                if kind.rsplit(SCOPE).next() != Some(type_name) {
                    return None;
                }
                node.child_by_field_name("value")?
            }
            _ => return None,
        };
        (list.kind() == INITIALIZER_LIST).then(|| named_children(list))
    }

    fn point(&self, node: Node) -> Option<Target> {
        let fields = self.fields(node, POINT_TYPE)?;
        let [x, y] = fields.as_slice() else {
            return None;
        };
        Some(Target::Point {
            x: self.length(*x)?,
            y: self.length(*y)?,
        })
    }

    fn pose(&self, node: Node) -> Option<Target> {
        let fields = self.fields(node, POSE_TYPE)?;
        let [x, y, heading] = fields.as_slice() else {
            return None;
        };
        Some(Target::Pose {
            x: self.length(*x)?,
            y: self.length(*y)?,
            heading: self.angle(*heading)?,
        })
    }

    fn literal(&self, node: Node) -> Option<(f64, String)> {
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
            USER_DEFINED_LITERAL => {
                let children = named_children(node);
                let number = children
                    .iter()
                    .find(|child| child.kind() == NUMBER_LITERAL)?;
                let suffix = children
                    .iter()
                    .find(|child| child.kind() == LITERAL_SUFFIX)?;
                let digits: String = self
                    .text(*number)
                    .chars()
                    .filter(|character| *character != DIGIT_SEPARATOR)
                    .collect();
                Some((digits.parse().ok()?, self.text(*suffix).to_owned()))
            }
            _ => None,
        }
    }

    fn length(&self, node: Node) -> Option<Length> {
        let (value, suffix) = self.literal(node)?;
        units::length(value, &suffix, range(node))
    }

    fn angle(&self, node: Node) -> Option<Angle> {
        let (value, suffix) = self.literal(node)?;
        units::angle(value, &suffix, range(node))
    }

    fn side(&self, node: Node) -> Option<DriveSide> {
        match self.text(node).rsplit(SCOPE).next()? {
            LEFT => Some(DriveSide::Left),
            RIGHT => Some(DriveSide::Right),
            _ => None,
        }
    }
}
