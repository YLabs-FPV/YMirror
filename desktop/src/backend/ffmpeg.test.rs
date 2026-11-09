use super::*;
use crate::goggles;

fn settings(bitrate_bps: u32, fps: u16, rate_control: RateControl) -> Settings {
    Settings {
        fps,
        bitrate_bps,
        rate_control,
        encoder: Encoder::X264,
        display: 0,
        play: None,
        max_picture: goggles::MAX_PICTURE,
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
fn the_buffer_holds_two_frames_under_the_goggles_picture_limit() {
    let command =
        capture_command(&settings(6_000_000, 60, RateControl::Cbr), Encoder::X264).unwrap();
    assert_eq!(value_after(&command, "-b:v"), "6000000");
    assert_eq!(value_after(&command, "-maxrate"), "6000000");
    // Two frames' worth: 6_000_000 / 60 * 2
    assert_eq!(value_after(&command, "-bufsize"), "200000");
}

#[test]
fn the_buffer_never_passes_the_goggles_picture_limit() {
    for (bitrate, fps) in [(24_000_000, 60), (40_000_000, 30)] {
        for rate_control in [RateControl::Cbr, RateControl::Vbr] {
            let (_, bufsize) = rate_limits(&settings(bitrate, fps, rate_control));
            assert_eq!(bufsize, goggles::MAX_PICTURE as u32 * 8, "at {bitrate}");
        }
    }
}

#[test]
fn a_small_buffer_still_has_a_floor() {
    // At a tiny bitrate the frame-based buffer would round to nothing
    let (_, bufsize) = rate_limits(&settings(10_000, 60, RateControl::Cbr));
    assert_eq!(bufsize, 128_000);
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

#[test]
fn only_encoders_that_refresh_get_restarted_for_a_keyframe() {
    for encoder in [
        Encoder::Nvenc,
        Encoder::X264,
        Encoder::Qsv,
        Encoder::VideoToolbox,
    ] {
        let args = encoder_args(encoder, RateControl::Cbr);
        let refresh = args
            .iter()
            .any(|a| a == "-intra-refresh" || a.contains("intra-refresh=1"));
        assert_eq!(refresh, refreshes(encoder), "{encoder:?}");
    }
}

#[test]
#[cfg(target_os = "macos")]
fn the_encoder_is_told_the_real_frame_rate_on_macos() {
    let command =
        capture_command(&settings(16_000_000, 60, RateControl::Cbr), Encoder::X264).unwrap();
    assert_eq!(value_after(&command, "-r"), "60");
    assert_eq!(value_after(&command, "-fps_mode"), "cfr");
}

#[test]
#[cfg(target_os = "macos")]
fn x264_is_tried_first_on_macos() {
    assert_eq!(auto_candidates()[0], Encoder::X264);
}
