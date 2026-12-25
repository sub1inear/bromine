/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use bromine_serial::stream::TextDecoder;

#[test]
fn text_reads_the_same_wherever_it_is_split() {
    let samples: [&[u8]; 5] = [
        "a\u{e9}\u{20ac}\u{1f916}z".as_bytes(),
        b"\xff\xc3\xc3\xa9",
        b"\xe2\x82",
        b"\xf0\x9f\x41\x80",
        b"",
    ];
    for bytes in samples {
        let whole = String::from_utf8_lossy(bytes);
        for first in 0..=bytes.len() {
            for second in first..=bytes.len() {
                let mut decoder = TextDecoder::default();
                let mut text = decoder.push(&bytes[..first]);
                text += &decoder.push(&bytes[first..second]);
                text += &decoder.push(&bytes[second..]);
                text += &decoder.finish();
                assert_eq!(text, whole);
            }
        }
    }
}
