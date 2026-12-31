use std::{hint::black_box, time::Instant};

use relay::session::{MAX_EVENTS, Session};

fn measure<T>(label: &str, count: usize, op: impl Fn() -> T) {
    black_box(op());
    let mut samples = [0_u128; 7];
    for sample in &mut samples {
        let start = Instant::now();
        for _ in 0..count {
            black_box(op());
        }
        *sample = start.elapsed().as_nanos() / count as u128;
    }
    samples.sort_unstable();
    println!(
        "{label} median {} ns per session",
        samples[samples.len() / 2]
    );
}

fn main() {
    let sample = Session::from_bytes(include_bytes!("../fixtures/express.relay")).unwrap();
    for (events, count) in [(sample.events.len(), 5000), (MAX_EVENTS, 20)] {
        let mut session = sample.clone();
        session.events = sample
            .events
            .iter()
            .cycle()
            .take(events)
            .cloned()
            .enumerate()
            .map(|(i, mut entry)| {
                entry.at_ms = i as u32;
                entry
            })
            .collect();
        let data = session.to_bytes().unwrap();
        println!("{events} events, {} bytes", data.len());
        measure("Encode and validate", count, || {
            black_box(&session).to_bytes().unwrap()
        });
        measure("Decode and validate", count, || {
            Session::from_bytes(black_box(&data)).unwrap()
        });
    }
}
