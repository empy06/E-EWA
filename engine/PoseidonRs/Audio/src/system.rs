//! The OpenAL device, the listener, the volume controls and the reverb:
//! `PoseidonOpenAL/SoundSystemOAL.cpp`.
//!
//! The C++ class keeps the list of waves, the lock, the streaming thread, the settings file and
//! the samples that the settings screen plays; those come from the configuration of the game.

use crate::efx;
use crate::math;
use crate::openal::{self, Al, Handle};
use crate::wave::{right_handed, Kind};
use crate::Vec3;

/// `SoundEnvironmentType`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Place {
    Plain,
    City,
    Forest,
    Mountains,
    Room,
    Other,
}

/// `SoundEnvironment`
#[derive(Clone, Copy, Debug)]
pub struct Environment {
    pub place: Place,
    pub size: f32,
    pub density: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Listener {
    pub position: Vec3,
    pub velocity: Vec3,
    pub direction: Vec3,
    pub up: Vec3,
}

/// What came of opening a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Opened {
    Yes,
    /// It is the one in use.
    Already,
    NoDevice,
    NoContext,
}

/// What came of switching on the reverb.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Reverb {
    On,
    Already,
    NotAvailable,
    NoSlot,
    NoEffect,
    NotSupported,
}

pub struct System {
    device: Handle,
    context: Handle,
    /// A device to switch to, with its context and name.
    next: Option<(Handle, Handle, Vec<u8>)>,
    /// Empty for the default device.
    selected: Vec<u8>,

    output_active: bool,
    simulation_running: bool,
    suspended: bool,

    /// The volume controls, from 0 to 10, by [`Kind`].
    volumes: [f32; 3],
    adjusts: [f32; 3],
    listener_gain: f32,
    // DIVERGENCE: in C++ it is whatever was in memory until it is set.
    listener: Listener,

    has_efx: bool,
    reverb_on: bool,
    slot: u32,
    effect: u32,
    environment: Environment,

    pub alloc_failures: i32,
}

impl Default for System {
    fn default() -> Self {
        Self {
            device: 0,
            context: 0,
            next: None,
            selected: Vec::new(),
            output_active: true,
            simulation_running: true,
            suspended: false,
            volumes: [5.0; 3],
            adjusts: [1.0; 3],
            listener_gain: 0.0,
            listener: Listener::default(),
            has_efx: false,
            reverb_on: false,
            slot: 0,
            effect: 0,
            environment: Environment { place: Place::Plain, size: 100.0, density: 0.5 },
            alloc_failures: 0,
        }
    }
}

impl System {
    /// `SoundSystemOAL::Init`, without the volumes.
    pub fn init(&mut self, al: &dyn Al) -> Opened {
        self.device = al.open_device(None);
        if self.device == 0 {
            return Opened::NoDevice;
        }
        self.context = al.create_context(self.device);
        if self.context == 0 {
            al.close_device(self.device);
            self.device = 0;
            return Opened::NoContext;
        }
        al.make_context_current(self.context);
        self.prepare_context(al);
        al.listener_3f(openal::POSITION, [0.0; 3]);
        al.listener_3f(openal::VELOCITY, [0.0; 3]);
        al.listener_orientation(&[0.0, 0.0, -1.0, 0.0, 1.0, 0.0]);
        Opened::Yes
    }

    fn prepare_context(&mut self, al: &dyn Al) {
        self.has_efx = al.has_efx(self.device);
        al.distance_model(openal::INVERSE_DISTANCE_CLAMPED);
        al.doppler_factor(1.0);
    }

    /// The end of `~SoundSystemOAL`, after [`System::disable_reverb`].
    pub fn close(&mut self, al: &dyn Al) {
        if self.context != 0 {
            al.make_context_current(0);
            al.destroy_context(self.context);
            self.context = 0;
        }
        if self.device != 0 {
            al.close_device(self.device);
            self.device = 0;
        }
    }

    /// The first part of `SoundSystemOAL::SwitchOutputDevice`. All waves have to be unloaded
    /// before the second. An empty name is the default device.
    pub fn open_next(&mut self, al: &dyn Al, name: &[u8]) -> Opened {
        if name == self.selected && self.device != 0 {
            return Opened::Already;
        }
        let device = al.open_device((!name.is_empty()).then_some(name));
        if device == 0 {
            return Opened::NoDevice;
        }
        let context = al.create_context(device);
        if context == 0 {
            al.close_device(device);
            return Opened::NoContext;
        }
        self.next = Some((device, context, name.to_vec()));
        Opened::Yes
    }

    /// The second part: puts the device in place of the old one. False if it cannot be used.
    ///
    /// The reverb is not set up again if it was on: C++ takes it for still being there.
    pub fn use_next(&mut self, al: &dyn Al) -> bool {
        let Some((device, context, name)) = self.next.take() else { return false };
        if self.context != 0 {
            al.make_context_current(0);
        }
        if !al.make_context_current(context) {
            if self.context != 0 {
                al.make_context_current(self.context);
            }
            al.destroy_context(context);
            al.close_device(device);
            return false;
        }
        if self.context != 0 {
            al.destroy_context(self.context);
        }
        if self.device != 0 {
            al.close_device(self.device);
        }
        (self.device, self.context, self.selected) = (device, context, name);
        self.suspended = false;
        al.process_context(context);
        self.prepare_context(al);
        place_listener(al, &self.listener);
        true
    }

    /// `SoundSystemOAL::ListOutputDevices`
    pub fn output_devices(al: &dyn Al) -> Vec<Vec<u8>> {
        al.device_names(openal::ALL_DEVICES_SPECIFIER)
            .filter(|names| !names.is_empty())
            .or_else(|| al.device_names(openal::DEVICE_SPECIFIER))
            .unwrap_or_default()
    }

    /// `SoundSystemOAL::GetCurrentOutputDevice`
    pub fn output_device(&self, al: &dyn Al) -> Vec<u8> {
        if self.selected.is_empty() {
            self.device_name(al).unwrap_or_default()
        } else {
            self.selected.clone()
        }
    }

    /// What OpenAL calls the device in use.
    pub fn device_name(&self, al: &dyn Al) -> Option<Vec<u8>> {
        if self.device == 0 {
            None
        } else {
            al.device_name(self.device)
        }
    }

    pub fn selected_device(&self) -> &[u8] {
        &self.selected
    }

    /// `SoundSystemOAL::Activate`
    pub fn activate(&mut self, al: &dyn Al, active: bool) {
        if self.context == 0 || self.output_active == active {
            return;
        }
        self.output_active = active;
        if !active {
            self.apply_listener_gain(al);
        }
        self.update_context(al);
        if active {
            self.apply_listener_gain(al);
        }
    }

    pub fn set_simulation_running(&mut self, al: &dyn Al, running: bool) {
        if self.simulation_running != running {
            self.simulation_running = running;
            self.update_context(al);
        }
    }

    /// `SoundSystemOAL::UpdateContextState`: nothing sounds if nobody listens and nothing moves.
    pub fn update_context(&mut self, al: &dyn Al) {
        let suspend = !self.output_active && !self.simulation_running;
        if self.context == 0 || self.suspended == suspend {
            return;
        }
        if suspend {
            al.suspend_context(self.context);
        } else {
            al.process_context(self.context);
        }
        self.suspended = suspend;
    }

    pub fn set_listener(&mut self, al: &dyn Al, listener: Listener) {
        self.listener = listener;
        place_listener(al, &listener);
    }

    /// Moves a volume control. All waves need `Wave::update_volume_adjust` then.
    pub fn set_volume(&mut self, al: &dyn Al, kind: Kind, volume: f32) {
        self.volumes[kind as usize] = volume.clamp(0.0, 10.0);
        let gains = self.volumes.map(math::exponential_volume);
        let [effect, speech, music] = gains;
        let max = max([music, effect, speech]);
        self.adjusts = gains.map(|gain| math::mixer_adjust(gain, max));
        self.apply_listener_gain(al);
    }

    fn apply_listener_gain(&mut self, al: &dyn Al) {
        let gain = math::listener_gain(max(self.volumes));
        self.listener_gain = if self.output_active { gain } else { 0.0 };
        al.listener_f(openal::GAIN, self.listener_gain);
    }

    /// `SoundSystemOAL::EnableEAX`
    pub fn enable_reverb(&mut self, al: &dyn Al) -> Reverb {
        if !self.has_efx {
            return Reverb::NotAvailable;
        }
        if self.reverb_on {
            return Reverb::Already;
        }
        self.slot = al.gen_effect_slot();
        if al.get_error() != openal::NO_ERROR {
            self.slot = 0;
            return Reverb::NoSlot;
        }
        self.effect = al.gen_effect();
        if al.get_error() != openal::NO_ERROR {
            al.delete_effect_slot(self.slot);
            (self.slot, self.effect) = (0, 0);
            return Reverb::NoEffect;
        }
        al.effect_i(self.effect, openal::EFFECT_TYPE, openal::EFFECT_EAXREVERB);
        if al.get_error() != openal::NO_ERROR {
            al.delete_effect(self.effect);
            al.delete_effect_slot(self.slot);
            (self.slot, self.effect) = (0, 0);
            return Reverb::NotSupported;
        }
        self.reverb_on = true;
        self.apply_environment(al);
        Reverb::On
    }

    /// `SoundSystemOAL::DeinitEFX`. The waves need `Wave::detach_reverb` first.
    pub fn disable_reverb(&mut self, al: &dyn Al) {
        self.reverb_on = false;
        if self.slot != 0 {
            al.effect_slot_i(self.slot, openal::EFFECTSLOT_EFFECT, openal::EFFECT_NULL);
        }
        if self.effect != 0 {
            al.delete_effect(self.effect);
            self.effect = 0;
        }
        if self.slot != 0 {
            al.delete_effect_slot(self.slot);
            self.slot = 0;
        }
    }

    /// Where waves send their sound for the reverb.
    pub fn reverb_slot(&self) -> Option<u32> {
        (self.reverb_on && self.slot != 0).then_some(self.slot)
    }

    pub fn set_environment(&mut self, al: &dyn Al, environment: Environment) {
        let old = &self.environment;
        // The limit is a double in C++.
        let same_density = f64::from((environment.density - old.density).abs()) < 0.05;
        let same_size = (environment.size - old.size).abs() < 1.0;
        if environment.place == old.place && same_size && same_density {
            return;
        }
        self.environment = environment;
        if self.reverb_on {
            self.apply_environment(al);
        }
    }

    fn apply_environment(&self, al: &dyn Al) {
        let name = match self.environment.place {
            Place::Plain => "plain",
            Place::Forest | Place::City => "city",
            Place::Mountains => "mountains",
            Place::Room => "room",
            Place::Other => "generic",
        };
        self.apply_reverb(al, name.as_bytes(), self.environment.size);
    }

    /// `SoundSystemOAL::ApplyEFXByName`
    pub fn apply_reverb(&self, al: &dyn Al, name: &[u8], size: f32) -> bool {
        self.reverb_on
            && self.slot != 0
            && self.effect != 0
            && efx::apply(al, self.effect, self.slot, name, size.clamp(2.0, 100.0))
    }

    pub fn volume(&self, kind: Kind) -> f32 {
        self.volumes[kind as usize]
    }
    /// The gain of waves of this kind.
    pub fn volume_adjust(&self, kind: Kind) -> f32 {
        self.adjusts[kind as usize]
    }
    pub fn listener_gain(&self) -> f32 {
        self.listener_gain
    }
    pub fn listener(&self) -> &Listener {
        &self.listener
    }
    pub fn is_suspended(&self) -> bool {
        self.suspended
    }
    pub fn has_reverb(&self) -> bool {
        self.has_efx
    }
    pub fn is_reverb_on(&self) -> bool {
        self.reverb_on
    }
}

fn place_listener(al: &dyn Al, listener: &Listener) {
    al.listener_3f(openal::POSITION, right_handed(listener.position));
    al.listener_3f(openal::VELOCITY, right_handed(listener.velocity));
    let ([x, y, z], [up_x, up_y, up_z]) =
        (right_handed(listener.direction), right_handed(listener.up));
    al.listener_orientation(&[x, y, z, up_x, up_y, up_z]);
}

/// `std::max` of a list: the first if nothing is above it.
fn max([first, rest @ ..]: [f32; 3]) -> f32 {
    rest.into_iter().fold(first, |max, value| if max < value { value } else { max })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::FakeAl;

    fn opened(al: &FakeAl) -> System {
        let mut system = System::default();
        assert_eq!(system.init(al), Opened::Yes);
        al.take_log();
        system
    }

    #[test]
    fn needs_a_device_and_a_context() {
        for (fail, expected) in [(1, Opened::NoDevice), (2, Opened::NoContext)] {
            let al = FakeAl::default();
            al.fail_in.set(fail);
            let mut system = System::default();
            assert_eq!(system.init(&al), expected);
            al.take_log();
            system.close(&al);
            assert!(al.take_log().is_empty());
        }
    }

    #[test]
    fn switching_the_device() {
        let al = FakeAl::default();
        let mut system = opened(&al);
        assert_eq!(system.open_next(&al, b""), Opened::Already);
        assert_eq!(system.open_next(&al, b"other"), Opened::Yes);
        assert!(system.use_next(&al));
        assert_eq!(system.output_device(&al), b"other");
        let calls = al.take_log();
        assert!(calls.contains(&"destroy_context 2".into()));
        assert!(calls.contains(&"close_device 1".into()));

        // If it does not work, the old one stays.
        assert_eq!(system.open_next(&al, b"broken"), Opened::Yes);
        al.fail_in.set(2);
        assert!(!system.use_next(&al));
        assert_eq!(system.output_device(&al), b"other");
        assert!(!system.use_next(&al));
    }

    #[test]
    fn devices_from_either_list() {
        let al = FakeAl::default();
        for old in [false, true] {
            al.old_list_only.set(old);
            assert_eq!(System::output_devices(&al), [b"device 0", b"device 1"]);
        }
    }

    #[test]
    fn suspended_if_nobody_listens_and_nothing_moves() {
        let al = FakeAl::default();
        let mut system = opened(&al);
        system.set_volume(&al, Kind::Music, 20.0);
        assert_eq!((system.volume(Kind::Music), system.listener_gain()), (10.0, 1.0));
        system.activate(&al, false);
        assert_eq!((system.is_suspended(), system.listener_gain()), (false, 0.0));
        system.set_simulation_running(&al, false);
        assert!(system.is_suspended());
        system.activate(&al, true);
        assert_eq!((system.is_suspended(), system.listener_gain()), (false, 1.0));
    }

    #[test]
    fn reverb_needs_every_part() {
        let al = FakeAl::default();
        let mut system = opened(&al);
        for (fail, expected) in
            [(1, Reverb::NoSlot), (2, Reverb::NoEffect), (3, Reverb::NotSupported)]
        {
            al.fail_in.set(fail);
            assert_eq!(system.enable_reverb(&al), expected);
            assert_eq!(system.reverb_slot(), None);
        }
        assert!(!system.apply_reverb(&al, b"city", 50.0));
        assert_eq!(system.enable_reverb(&al), Reverb::On);
        assert_eq!(system.enable_reverb(&al), Reverb::Already);
        assert!(system.reverb_slot().is_some());

        al.take_log();
        let near = Environment { place: Place::Plain, size: 100.5, density: 0.52 };
        system.set_environment(&al, near);
        assert!(al.take_log().is_empty());
        system.set_environment(&al, Environment { place: Place::Room, ..near });
        assert!(!al.take_log().is_empty());
        system.disable_reverb(&al);
        assert_eq!(system.reverb_slot(), None);
        assert_eq!(al.take_log().len(), 3);
    }

    #[test]
    fn no_reverb_without_the_extension() {
        let al = FakeAl::default();
        al.efx.set(false);
        assert_eq!(opened(&al).enable_reverb(&al), Reverb::NotAvailable);
    }
}
