/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

pub mod device;
mod packets;
pub mod ports;
pub mod stream;
pub mod upload;

pub use packets::FileInfo;
pub use vex_v5_serial::protocol::cdc2::file::FileTransferTarget;

pub trait Reporter {
    fn debug(&mut self, text: &str);
    fn info(&mut self, text: &str);
    fn warn(&mut self, text: &str);
    fn confirm(&mut self, question: &str, default: bool) -> bool;
    fn progress(&mut self, task: &str, done: u64, total: u64);
}
