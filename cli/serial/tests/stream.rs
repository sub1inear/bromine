/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

use bromine_serial::stream::{Frame, FrameDecoder, Record, cobs_decode};

const FULL_BLOCK: usize = 254;

fn cobs_encode(data: &[u8]) -> Vec<u8> {
    let mut encoded = vec![0];
    let mut start = 0;
    for (index, byte) in data.iter().enumerate() {
        if *byte != 0 {
            encoded.push(*byte);
        }
        let length = encoded.len() - start;
        if *byte == 0 || (length > FULL_BLOCK && index + 1 < data.len()) {
            encoded[start] = length as u8;
            start = encoded.len();
            encoded.push(0);
        }
    }
    encoded[start] = (encoded.len() - start) as u8;
    encoded
}

fn frames(records: Vec<Record>) -> Vec<Frame> {
    records
        .into_iter()
        .map(|record| match record {
            Record::Frame(frame) => frame,
            Record::Invalid(bytes) => panic!("invalid frame {bytes:x?}"),
        })
        .collect()
}

#[test]
fn cobs_round_trips_every_length() {
    for length in 0..1100 {
        for period in [1, 2, 7, 254, 255, 256, 5000] {
            let data: Vec<u8> = (0..length)
                .map(|i| {
                    if i % period == period - 1 {
                        0
                    } else {
                        i as u8 | 1
                    }
                })
                .collect();
            let encoded = cobs_encode(&data);
            assert!(!encoded.contains(&0));
            assert_eq!(cobs_decode(&encoded), Some(data), "{length} {period}");
        }
    }
}

#[test]
fn damaged_cobs_is_rejected() {
    for bytes in [&[0][..], &[2], &[5, 1, 2], &[1, 0], &[255, 1]] {
        assert_eq!(cobs_decode(bytes), None, "{bytes:x?}");
    }
}

#[test]
fn frames_split_anywhere_decode_the_same() {
    let mut wire = Vec::new();
    let expected: Vec<Frame> = [
        (b"sout", &b"hello\0world"[..]),
        (b"serr", b""),
        (b"kdbg", &[0; 300]),
    ]
    .into_iter()
    .map(|(stream, payload)| {
        wire.extend(cobs_encode(&[&stream[..], payload].concat()));
        wire.push(0);
        Frame {
            stream: stream.to_vec(),
            payload: payload.to_vec(),
        }
    })
    .collect();
    for split in 0..=wire.len() {
        let mut decoder = FrameDecoder::default();
        let mut records = decoder.push(&wire[..split]);
        records.extend(decoder.push(&wire[split..]));
        assert_eq!(frames(records), expected, "{split}");
    }
}

#[test]
fn text_between_frames_does_not_lose_the_next_frame() {
    let mut decoder = FrameDecoder::default();
    let mut wire = b"boot text\0\0".to_vec();
    wire.extend(cobs_encode(b"soutok"));
    wire.push(0);
    let records = decoder.push(&wire);
    assert!(matches!(&records[0], Record::Invalid(bytes) if bytes == b"boot text"));
    assert!(matches!(&records[1], Record::Frame(frame) if frame.payload == b"ok"));
    assert_eq!(records.len(), 2);
}
