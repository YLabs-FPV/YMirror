use super::*;

const HEADER: &[u8] = &[b'F', b'L', b'V', 1, 1, 0, 0, 0, 9, 0, 0, 0, 0];

fn tag(kind: u8, body: &[u8]) -> Vec<u8> {
    let size = body.len() as u32;
    let mut tag = vec![kind];
    tag.extend_from_slice(&size.to_be_bytes()[1..]);
    tag.extend_from_slice(&[0; 7]);
    tag.extend_from_slice(body);
    tag.extend_from_slice(&(size + 11).to_be_bytes());
    tag
}

fn frame_tag(nals: &[&[u8]]) -> Vec<u8> {
    let mut body = vec![0x27, 1, 0, 0, 0];
    for nal in nals {
        body.extend_from_slice(&(nal.len() as u32).to_be_bytes());
        body.extend_from_slice(nal);
    }
    tag(9, &body)
}

fn config_tag() -> Vec<u8> {
    let mut body = vec![0x17, 0, 0, 0, 0];
    body.extend_from_slice(&[1, 100, 0, 42, 0xFF, 0xE1, 0, 2, 0x67, 0x64, 1, 0, 1, 0x68]);
    tag(9, &body)
}

#[test]
fn reads_the_parameter_sets_then_the_pictures() {
    let stream = [
        HEADER,
        &config_tag(),
        &frame_tag(&[&[0x65, 1, 2], &[0x06, 9]]),
    ]
    .concat();
    let items = Reader::new().push(&stream).unwrap();
    assert_eq!(
        items,
        [
            Item::Config {
                sps: Some(vec![0x67, 0x64]),
                pps: Some(vec![0x68]),
            },
            Item::Frame(vec![vec![0x65, 1, 2], vec![0x06, 9]]),
        ]
    );
}

#[test]
fn a_picture_split_across_reads_waits_for_its_end() {
    let stream = [HEADER, &frame_tag(&[&[0x41, 7, 7, 7]])].concat();
    let mut reader = Reader::new();
    let (head, tail) = stream.split_at(stream.len() - 3);
    assert_eq!(reader.push(head).unwrap(), []);
    assert_eq!(
        reader.push(tail).unwrap(),
        [Item::Frame(vec![vec![0x41, 7, 7, 7]])]
    );
}

#[test]
fn skips_audio_and_other_codecs() {
    let hevc = tag(9, &[0x2C, 1, 0, 0, 0, 0, 0, 0, 1, 0x40]);
    let stream = [HEADER, &tag(8, &[0xAF, 1, 2, 3]), &hevc].concat();
    assert_eq!(Reader::new().push(&stream).unwrap(), []);
}

#[test]
fn refuses_what_is_not_flv() {
    assert!(Reader::new().push(&[0x47; 64]).is_err());
}
