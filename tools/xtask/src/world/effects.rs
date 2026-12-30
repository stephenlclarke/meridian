//! Independent Sound.swift transcription. No desktop synthesis or playback.
use super::*;
fn wave(name: &str, duration: f64, frequency: fn(f64) -> f64) -> Vec<u8> {
    const RATE: u32 = 22050;
    let count = (duration * f64::from(RATE)) as u32;
    let mut out = b"RIFF".to_vec();
    out.extend((36 + 2 * count).to_le_bytes());
    out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    out.extend(RATE.to_le_bytes());
    out.extend((RATE * 2).to_le_bytes());
    out.extend(b"\x02\0\x10\0data");
    out.extend((count * 2).to_le_bytes());
    let mut phase = 0.0;
    let mut noise = 0x454c4954_u32;
    for i in 0..count {
        let p = f64::from(i) / f64::from(count);
        phase += frequency(p) / f64::from(RATE);
        noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
        let high = if name == "explosion" {
            noise & 1 != 0
        } else {
            phase.fract() >= 0.5
        };
        let sample = (if high { 5000.0 } else { -5000.0 } * (1.0 - p)) as i16;
        out.extend(sample.to_le_bytes());
    }
    out
}
pub(super) fn run(args: &[String]) -> Result<()> {
    if !args.is_empty() && args != ["--check"] {
        return Err("world effects [--check]".into());
    }
    let path = root()
        .canonicalize()?
        .join("crates/meridian-desktop/src/audio/fixtures");
    type Cue = (&'static str, f64, fn(f64) -> f64);
    let cues: [Cue; 6] = [
        ("laser", 0.12, |p| 1100. - 900. * p),
        ("launch", 0.8, |p| 180. + 800. * p),
        ("dock", 0.6, |p| 900. - 700. * p),
        ("explosion", 0.35, |p| 60. + 30. * p),
        ("ping", 0.1, |_| 880.),
        ("ecm", 0.3, |p| {
            600. + (p * std::f64::consts::PI * 12.).sin() * 300.
        }),
    ];
    let mut files = vec![];
    let mut fixtures = vec![];
    for (name, duration, f) in cues {
        let bytes = wave(name, duration, f);
        fixtures.push(json!({"name":name,"bytes":bytes.len(),"samples":(bytes.len()-44)/2,"sha256":sha(&bytes)}));
        files.push((path.join(format!("{name}.wav")), bytes))
    }
    // Retain the original provenance label when reproducing its exact manifest.
    let manifest = json!({"referenceCommit":REV,"source":"Sources/L337Core/Sound.swift","method":"independent Python transcription, not an executed Swift oracle","fixtures":fixtures});
    files.push((path.join("manifest.json"), pretty(&manifest)?));
    publish(&files, !args.is_empty())
}
#[test]
fn all_independent_waves() -> Result<()> {
    run(&["--check".into()])
}
