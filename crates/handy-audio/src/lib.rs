//! Real-time Sonido synth + multi-FX audio engine for Handy (`dlopen` ALSA).

pub mod alsa_out;
pub mod engine;
pub mod jack;

pub use engine::{AudioCmd, AudioTelemetry, PocketAudioHost, PocketDsp, RigMeta, SCOPE_LEN};
pub use sonido_synth::{ArpDivision, ArpPattern, EngineKind, FACTORY_PATCHES, SynthPatch};
