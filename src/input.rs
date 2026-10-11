pub mod flv;
pub mod source;

/// One picture as the encoder made it: its NAL units, without start codes
pub type Frame = Vec<Vec<u8>>;
