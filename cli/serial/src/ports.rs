/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use anyhow::{Context, Result};
use serde::Serialize;
use serialport::SerialPortType;

const VEX_VID: u16 = 0x2888;
const LEGACY_VID: u16 = 0x0501;
const CONTROLLER_PID: u16 = 0x0503;
const VEX_NAMES: [&str; 2] = ["VEX", "V5"];
const USER_NAMES: [&str; 1] = ["User"];
const SYSTEM_NAMES: [&str; 2] = ["System", "Communications"];
const CONTROLLER_NAMES: [&str; 1] = ["Controller"];
const BRAIN_NAME: &str = "Brain";
const SYSTEM_INTERFACE: u8 = 0;
const CONTROLLER_INTERFACE: u8 = 1;
const USER_INTERFACE: u8 = 2;
const MAC_SYSTEM_SUFFIX: char = '1';
const MAC_CONTROLLER_SUFFIX: char = '2';
const MAC_USER_SUFFIX: char = '3';
const MAC_CALL_IN_PREFIX: &str = "/dev/tty.";
const PAIR: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortKind {
    User,
    System,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Port {
    pub device: String,
    #[serde(rename = "desc")]
    pub description: String,
    #[serde(skip)]
    pid: Option<u16>,
    #[serde(skip)]
    interface: Option<u8>,
}

impl Port {
    pub fn is_controller(&self) -> bool {
        self.pid == Some(CONTROLLER_PID)
            || CONTROLLER_NAMES
                .iter()
                .any(|name| self.description.contains(name))
    }

    fn named(&self, names: &[&str]) -> bool {
        names.iter().any(|name| self.description.contains(name))
    }

    fn mac_suffix(&self, suffix: char) -> bool {
        self.device.ends_with(suffix)
    }
}

pub fn vex_ports() -> Result<Vec<Port>> {
    let ports = serialport::available_ports().context("listing serial ports")?;
    Ok(ports
        .into_iter()
        .filter(|port| {
            !(cfg!(target_os = "macos") && port.port_name.starts_with(MAC_CALL_IN_PREFIX))
        })
        .filter_map(|port| {
            let (vid, pid, description, interface) = match port.port_type {
                SerialPortType::UsbPort(usb) => (
                    Some(usb.vid),
                    Some(usb.pid),
                    usb.product.unwrap_or_default(),
                    usb.interface,
                ),
                _ => (None, None, String::new(), None),
            };
            let vex = matches!(vid, Some(VEX_VID | LEGACY_VID))
                || VEX_NAMES
                    .iter()
                    .any(|name| description.contains(name) || port.port_name.contains(name));
            vex.then_some(Port {
                device: port.port_name,
                description,
                pid,
                interface,
            })
        })
        .collect())
}

pub fn find_v5_ports(kind: PortKind) -> Result<Vec<Port>> {
    Ok(classify(vex_ports()?, kind))
}

fn classify(ports: Vec<Port>, kind: PortKind) -> Vec<Port> {
    let select = |test: &dyn Fn(&Port) -> bool| -> Vec<Port> {
        ports.iter().filter(|port| test(port)).cloned().collect()
    };
    let (mut user, mut system, controllers) = if cfg!(target_os = "macos") {
        (
            select(&|p| p.mac_suffix(MAC_USER_SUFFIX)),
            select(&|p| p.mac_suffix(MAC_SYSTEM_SUFFIX)),
            select(&|p| p.mac_suffix(MAC_CONTROLLER_SUFFIX)),
        )
    } else {
        let controllers =
            select(&|p| p.is_controller() || p.interface == Some(CONTROLLER_INTERFACE));
        let brain = |p: &Port| !controllers.contains(p);
        (
            select(&|p| brain(p) && (p.interface == Some(USER_INTERFACE) || p.named(&USER_NAMES))),
            select(&|p| {
                brain(p) && (p.interface == Some(SYSTEM_INTERFACE) || p.named(&SYSTEM_NAMES))
            }),
            controllers.clone(),
        )
    };

    let rest = |taken: &[Port]| -> Vec<Port> {
        ports
            .iter()
            .filter(|p| !taken.contains(p) && !controllers.contains(p))
            .cloned()
            .collect()
    };
    if user.len() > system.len() {
        system = rest(&user);
    } else if system.len() > user.len() {
        user = rest(&system);
    }

    if user.len() == system.len() && !user.is_empty() {
        return match kind {
            PortKind::User => user,
            PortKind::System => system.into_iter().chain(controllers).collect(),
        };
    }

    if ports.len() == PAIR {
        let mut sorted = ports.clone();
        sorted.sort_by_key(|p| natural_key(&p.device));
        return match kind {
            PortKind::User => vec![sorted[1].clone()],
            PortKind::System => match sorted.iter().find(|p| p.description.contains(BRAIN_NAME)) {
                Some(brain) => vec![brain.clone()],
                None => std::iter::once(sorted[0].clone())
                    .chain(controllers)
                    .collect(),
            },
        };
    }

    controllers
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Chunk {
    Number(u64),
    Text(String),
}

fn natural_key(name: &str) -> Vec<Chunk> {
    let mut chunks = Vec::new();
    let mut rest = name;
    while !rest.is_empty() {
        let digits = rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len());
        if digits > 0 {
            chunks.push(Chunk::Number(rest[..digits].parse().unwrap_or(u64::MAX)));
            rest = &rest[digits..];
            continue;
        }
        let text = rest
            .find(|c: char| c.is_ascii_digit())
            .unwrap_or(rest.len());
        chunks.push(Chunk::Text(rest[..text].to_lowercase()));
        rest = &rest[text..];
    }
    chunks
}
