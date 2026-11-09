use super::*;

fn answer(request: &Packet, body: &[u8]) -> Packet {
    Packet {
        sender: request.receiver,
        receiver: request.sender,
        sequence: request.sequence,
        response: true,
        ack: Ack::None,
        command_set: request.command_set,
        command_id: request.command_id,
        body: body.to_vec(),
    }
}

fn only(mut packets: Vec<Packet>) -> Packet {
    assert_eq!(packets.len(), 1, "{packets:?}");
    packets.remove(0)
}

const MS: Duration = Duration::from_millis(1);

#[test]
fn heartbeat_identity_then_simulator_mode() {
    let t = Instant::now();
    let mut h = Handshake::new(t);

    let beat = only(h.poll(t).unwrap());
    assert_eq!((beat.receiver, beat.command()), (GOGGLES, HEARTBEAT));
    assert_eq!(beat.body, HEARTBEAT_BODY);
    assert_eq!(
        h.receive(&answer(&beat, &[0, 0, 0, 0x20, 0, 0, 0]), t + MS),
        None
    );

    let who = only(h.poll(t + 2 * MS).unwrap());
    assert_eq!((who.receiver, who.command()), (SYSTEM, IDENTITY));
    let mut body = vec![0];
    body.extend_from_slice(b"E3T ZV901 AC Jun  5 2025\0\0");
    assert_eq!(
        h.receive(&answer(&who, &body), t + 3 * MS),
        Some(Change::Identified("E3T ZV901 AC Jun  5 2025".into()))
    );
    assert_eq!(h.phase(), Phase::Identified);

    let sim = only(h.poll(t + 4 * MS).unwrap());
    assert_eq!((sim.receiver, sim.command()), (GOGGLES, SIMULATOR));
    assert_eq!(sim.body, SIMULATOR_ON);
    assert_eq!(
        h.receive(&answer(&sim, &[0]), t + 5 * MS),
        Some(Change::Ready)
    );
    assert_eq!(h.phase(), Phase::Ready);
}

#[test]
fn identity_waits_for_the_first_answered_heartbeat() {
    let t = Instant::now();
    let mut h = Handshake::new(t);
    only(h.poll(t).unwrap());
    assert!(h.poll(t + 100 * MS).unwrap().is_empty());
}

#[test]
fn simulator_mode_is_asked_again_until_accepted() {
    let t = Instant::now();
    let mut h = Handshake::new(t);
    let beat = only(h.poll(t).unwrap());
    h.receive(&answer(&beat, &[0]), t);
    let who = only(h.poll(t).unwrap());
    h.receive(&answer(&who, &[0, b'E']), t);
    only(h.poll(t).unwrap());

    // Not in Virtual Flight: no answer. Heartbeats keep the link alive
    let mut now = t;
    let mut asked = 0;
    for _ in 0..6 {
        now += HEARTBEAT_EVERY;
        for p in h.poll(now).unwrap() {
            match p.command() {
                HEARTBEAT => assert_eq!(h.receive(&answer(&p, &[0]), now), None),
                SIMULATOR => asked += 1,
                other => panic!("{other:?}"),
            }
        }
    }
    assert_eq!(asked, 3);
    assert_eq!(h.phase(), Phase::Identified);
}

#[test]
fn a_refusal_is_reported_once_per_status() {
    let t = Instant::now();
    let mut h = Handshake::new(t);
    let beat = only(h.poll(t).unwrap());
    h.receive(&answer(&beat, &[0]), t);
    let who = only(h.poll(t).unwrap());
    h.receive(&answer(&who, &[0]), t);

    let sim = only(h.poll(t).unwrap());
    assert_eq!(
        h.receive(&answer(&sim, &[0xE0]), t),
        Some(Change::SimulatorRefused(0xE0))
    );
    let later = t + ASK_AGAIN;
    let again: Vec<_> = h
        .poll(later)
        .unwrap()
        .into_iter()
        .filter(|p| p.command() == SIMULATOR)
        .collect();
    assert_eq!(h.receive(&answer(&again[0], &[0xE0]), later), None);
}

#[test]
fn an_answer_must_match_the_request() {
    let t = Instant::now();
    let mut h = Handshake::new(t);
    let beat = only(h.poll(t).unwrap());
    let mut wrong = answer(&beat, &[0]);
    wrong.sender = SYSTEM;
    h.receive(&wrong, t);
    // Still no answer counted, so identity isn't asked yet
    assert!(h.poll(t + MS).unwrap().is_empty());
}

#[test]
fn silence_loses_the_goggles() {
    let t = Instant::now();
    let mut h = Handshake::new(t);
    h.poll(t).unwrap();
    assert!(h.poll(t + FIRST_ANSWER).is_err());

    let mut h = Handshake::new(t);
    let beat = only(h.poll(t).unwrap());
    h.receive(&answer(&beat, &[0]), t);
    assert!(h.poll(t + SILENCE - MS).is_ok());
    assert!(h.poll(t + SILENCE).is_err());
}

#[test]
fn sequences_skip_requests_still_waiting() {
    let t = Instant::now();
    let mut h = Handshake::new(t);
    let beat = only(h.poll(t).unwrap());
    assert_eq!(beat.sequence, 0);
    // Wrap the counter around to the pending heartbeat's number
    h.sequence = u16::MAX;
    assert_eq!(h.next_sequence(), u16::MAX);
    assert_eq!(h.next_sequence(), 1);
}
