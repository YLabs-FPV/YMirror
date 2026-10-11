pub mod flv;
pub mod net;
pub mod source;
pub mod wire;

/// One picture as the encoder made it: its NAL units, without start codes
pub type Frame = Vec<Vec<u8>>;
