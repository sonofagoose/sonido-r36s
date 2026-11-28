//! Pure, platform-independent control, stick, and mode engine for Handy.

pub mod input;
pub mod midi_mode;
pub mod mode;
pub mod sonido_mode;
pub mod stick;

pub use input::{Button, ButtonMask, InputFrame, InputTracker, RawInput};
pub use midi_mode::{MidiControllerMode, MidiPage};
pub use mode::{
    AccentFamily, AppMode, AppShell, ArpPatternSpec, ArpVisual, AudioStatus, GuideEntry,
    ModeOutputs, PadTile, ParamBar, RigDescriptor, StageLayout, StickView, SynthAction,
    ToggleBadge, UiSnapshot,
};
pub use sonido_mode::{PocketSonidoMode, SonidoView};
pub use stick::{StickBaseMode, StickEngine, StickState};
