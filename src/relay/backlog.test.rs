use super::*;

fn queue(pictures: &str) -> VecDeque<Frame> {
    pictures
        .chars()
        .map(|c| vec![vec![if c == 'I' { 0x65 } else { 0x41 }, 0]])
        .collect()
}

fn skipping(skip: usize) -> Cut {
    Cut {
        skip,
        need_keyframe: false,
    }
}

#[test]
fn keeps_up_when_there_is_nothing_to_skip() {
    assert_eq!(cut(&queue(""), 30), skipping(0));
    assert_eq!(cut(&queue("P"), 30), skipping(0));
    assert_eq!(cut(&queue("IPP"), 30), skipping(0));
}

#[test]
fn jumps_to_the_newest_keyframe_waiting() {
    assert_eq!(cut(&queue("PPIPP"), 30), skipping(2));
    assert_eq!(cut(&queue("IPPIPIP"), 30), skipping(5));
}

#[test]
fn a_few_pictures_behind_is_left_to_catch_up() {
    assert_eq!(cut(&queue("PPPP"), 30), skipping(0));
}

#[test]
fn far_behind_with_no_keyframe_waits_for_the_next_one() {
    assert_eq!(
        cut(&queue("PPPPP"), 4),
        Cut {
            skip: 5,
            need_keyframe: true,
        }
    );
}
