use super::*;

fn settings(bitrate_bps: u32, fps: u16, rate_control: RateControl) -> Settings {
    Settings {
        pi: "127.0.0.1".into(),
        name: "test".into(),
        width: 1920,
        height: 1080,
        fps,
        bitrate_bps,
        rate_control,
        encoder: Encoder::X264,
        display: 0,
        play: None,
    }
}

/// `Command` has no public accessor for a flag's value, so find the string
/// right after it.
fn value_after(command: &Command, flag: &str) -> String {
    let args: Vec<String> = command
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let i = args.iter().position(|a| a == flag).unwrap();
    args[i + 1].clone()
}

#[test]
fn cbr_allows_a_little_headroom_for_a_keyframe() {
    let settings = settings(6_000_000, 60, RateControl::Cbr);
    let command = capture_command(&settings, Encoder::X264).unwrap();
    assert_eq!(value_after(&command, "-b:v"), "6000000");
    // 1.5x the target
    assert_eq!(value_after(&command, "-maxrate"), "9000000");
    // Six frames' worth: 6_000_000 / 60 * 6
    assert_eq!(value_after(&command, "-bufsize"), "600000");
}

#[test]
fn vbr_allows_headroom_above_the_target() {
    let settings = settings(6_000_000, 60, RateControl::Vbr);
    let command = capture_command(&settings, Encoder::X264).unwrap();
    assert_eq!(value_after(&command, "-b:v"), "6000000");
    // 3x the target
    assert_eq!(value_after(&command, "-maxrate"), "18000000");
    // Ten frames' worth: 6_000_000 / 60 * 10
    assert_eq!(value_after(&command, "-bufsize"), "1000000");
}

#[test]
fn a_small_buffer_still_has_a_floor() {
    // At a tiny bitrate the frame-based buffer would round to nothing; both
    // modes keep a minimum worth actually buffering.
    let settings = settings(10_000, 60, RateControl::Cbr);
    let command = capture_command(&settings, Encoder::X264).unwrap();
    assert_eq!(value_after(&command, "-bufsize"), "128000");
}

#[test]
fn only_nvenc_takes_a_rate_control_flag() {
    assert_eq!(
        encoder_args(Encoder::Nvenc, RateControl::Cbr)
            .windows(2)
            .find(|w| w[0] == "-rc")
            .map(|w| w[1].clone()),
        Some("cbr".to_string())
    );
    assert_eq!(
        encoder_args(Encoder::Nvenc, RateControl::Vbr)
            .windows(2)
            .find(|w| w[0] == "-rc")
            .map(|w| w[1].clone()),
        Some("vbr".to_string())
    );
    for encoder in [Encoder::X264, Encoder::Qsv, Encoder::VideoToolbox] {
        assert!(!encoder_args(encoder, RateControl::Vbr).contains(&"-rc".to_string()));
    }
}

#[test]
fn x264_bounds_its_own_thread_count() {
    // `slices=1` (required by the goggles) leaves x264 no way to
    // slice-thread; left to `threads=0` (auto) it frame-threads instead,
    // which on a many-core machine costs several frames of pipeline depth
    // for latency the goggles can't spend. Pinned to what OBS's own x264
    // settings (measured well under what ours were) use.
    let args = encoder_args(Encoder::X264, RateControl::Cbr);
    let params = args
        .iter()
        .position(|a| a == "-x264-params")
        .map(|i| args[i + 1].as_str())
        .unwrap();
    assert!(params.contains("threads=4"));
}
