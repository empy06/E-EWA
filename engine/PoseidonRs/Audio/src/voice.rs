//! Voice over net: what players say to each other.
//!
//! Left out: the codecs and what goes over the network (`VonApp`, `VonTransport`, `OpusCodec`),
//! which come with the rest of the network code; `VonCapture.cpp`, `VonSpeaker.cpp` and
//! `MicLoopback.cpp`, which only pass calls on to the backend; and `PCMCodec.hpp`, which only
//! tests use.

pub mod jitter;
pub mod microphone;
pub mod net;
pub mod speaker;
