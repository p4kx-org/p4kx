// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The decode path against the official RFC 8251 Opus decoder test vectors, kept outside the
//! repository.

use std::env;
use std::fs;
use std::io::Write;
use std::path::PathBuf;

use p4kx_audio::Wem;
use p4kx_testkit::{TestOpusPackets, wwise_opus_wem};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const VECTORS: usize = 12;
const MAX_LSB: u16 = 1;
const MIN_SNR_DB: f64 = 90.0;
const STEREO_LAYOUT: u32 = (0x3 << 12) | (1 << 8) | 2;

const PCM_WAV_HEADER_BYTES: usize = 44;

/// Each packet follows its big-endian length and the encoder's final range.
fn packets(bit: &[u8]) -> Result<Vec<Vec<u8>>, &'static str> {
    let mut packets = Vec::new();
    let mut rest = bit;
    while let Some((header, tail)) = rest.split_first_chunk::<8>() {
        let len = header
            .first_chunk::<4>()
            .map(|len| u32::from_be_bytes(*len))
            .and_then(|len| usize::try_from(len).ok())
            .ok_or("a packet length is unreadable")?;
        let (packet, next) = tail
            .split_at_checked(len)
            .ok_or("a packet runs past the file")?;
        packets.push(packet.to_vec());
        rest = next;
    }
    if !rest.is_empty() {
        return Err("truncated packet header");
    }
    if packets.is_empty() {
        return Err("empty Opus vector");
    }
    Ok(packets)
}

fn wav_payload(wav: &[u8]) -> Result<&[u8], &'static str> {
    wav.get(PCM_WAV_HEADER_BYTES..)
        .filter(|payload| !payload.is_empty())
        .ok_or("missing stereo WAV payload")
}

/// Measures peak error and signal-to-noise ratio over matching stereo PCM frames.
fn compare(reference: &[u8], decoded: &[u8]) -> Result<(u16, f64), &'static str> {
    if reference.is_empty() || reference.len() != decoded.len() {
        return Err("expected equal, nonempty PCM streams");
    }
    if !reference.len().is_multiple_of(size_of::<[i16; 2]>()) {
        return Err("incomplete stereo PCM frame");
    }
    let (mut power, mut noise, mut worst) = (0.0_f64, 0.0_f64, 0_u16);
    for (&expected, &got) in reference
        .as_chunks::<2>()
        .0
        .iter()
        .zip(decoded.as_chunks::<2>().0)
    {
        let expected = i16::from_le_bytes(expected);
        let got = i16::from_le_bytes(got);
        power += f64::from(expected).powi(2);
        noise += (f64::from(expected) - f64::from(got)).powi(2);
        worst = worst.max(expected.abs_diff(got));
    }
    let snr = if noise == 0.0 {
        f64::INFINITY
    } else {
        10.0 * (power / noise).log10()
    };
    Ok((worst, snr))
}

#[test]
#[ignore = "RFC 8251 vectors: set P4KX_OPUS_VECTORS and pass --ignored"]
fn wav_decoding_matches_the_rfc_8251_test_vectors() -> TestResult {
    let folder = env::var_os("P4KX_OPUS_VECTORS")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .ok_or("set P4KX_OPUS_VECTORS to the RFC 8251 test vector directory")?;
    let mut failures = Vec::new();
    for vector in 1..=VECTORS {
        let name = |suffix: &str| folder.join(format!("testvector{vector:02}{suffix}"));
        let encoded = TestOpusPackets {
            packets: packets(&fs::read(name(".bit"))?)?,
            pre_skip: 0,
        };
        let wem = wwise_opus_wem(2, &encoded, u32::MAX, STEREO_LAYOUT, 1).bytes();
        let mut wav = Vec::new();
        Wem::parse(wem.as_slice())?.write_wav(&mut wav)?;
        let decoded = wav_payload(&wav)?;
        let first = compare(&fs::read(name(".dec"))?, decoded)?;
        let second = compare(&fs::read(name("m.dec"))?, decoded)?;
        let passes = |(worst, snr): (u16, f64)| worst <= MAX_LSB || snr >= MIN_SNR_DB;
        writeln!(
            std::io::stderr(),
            "vector {vector:02}: {} packets, .dec {first:?}, m.dec {second:?}",
            encoded.packets.len()
        )?;
        if !passes(first) && !passes(second) {
            failures.push(vector);
        }
    }
    assert!(
        failures.is_empty(),
        "vectors off the reference: {failures:?}"
    );
    Ok(())
}

#[test]
fn packet_stream_requires_complete_headers_and_bodies() {
    let packet = [0, 0, 0, 1, 0, 0, 0, 0, 0xf8];
    assert_eq!(
        packets(&packet),
        Ok(vec![vec![0xf8]]),
        "one complete packet"
    );
    assert!(packets(&[]).is_err(), "empty stream");
    assert!(
        packets(&[0, 0, 0, 1, 0, 0, 0, 0]).is_err(),
        "missing packet body"
    );
    let mut truncated = packet.to_vec();
    for _ in 1..8 {
        truncated.push(0);
        assert!(packets(&truncated).is_err(), "partial trailing header");
    }
}

#[test]
fn comparison_requires_complete_matching_stereo_frames() -> TestResult {
    assert!(wav_payload(&[]).is_err(), "missing WAV header");
    assert!(
        wav_payload(&[0; PCM_WAV_HEADER_BYTES]).is_err(),
        "missing WAV data"
    );
    for length in 0..4 {
        let bytes = vec![0; length];
        assert!(
            compare(&bytes, &bytes).is_err(),
            "empty or incomplete frame"
        );
    }
    assert!(compare(&[0; 4], &[0; 8]).is_err(), "unequal frame counts");
    let (worst, snr) = compare(&[0, 1, 0, 0], &[0, 1, 1, 0])?;
    assert_eq!(worst, 1, "one low bit differs on the right channel");
    assert!(
        (snr - 48.165).abs() < 0.001,
        "left channel contributes 256 squared"
    );
    Ok(())
}
