use std::ffi::CStr;

use super::api::{Basics, Extras, gl};

pub(crate) struct Profile {
    major: u32,
    minor: u32,
    compatibility: bool,
    forward_compatible: bool,
    embedded: bool,
}

impl Profile {
    pub(crate) fn detect(basics: &Basics) -> Option<Self> {
        let text = unsafe { (basics.get_string)(gl::VERSION) };
        if text.is_null() {
            return None;
        }
        let text = unsafe { CStr::from_ptr(text.cast()) }.to_str().ok()?;
        let embedded = text.starts_with("OpenGL ES");
        let digits = text.trim_start_matches(|c: char| !c.is_ascii_digit());
        let mut numbers = digits
            .split(|c: char| !c.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .map(|part| part.parse::<u32>().unwrap_or(0));
        let major = numbers.next()?;
        let minor = numbers.next().unwrap_or(0);
        let mut profile = Self {
            major,
            minor,
            compatibility: false,
            forward_compatible: false,
            embedded,
        };
        if profile.at_least(3, 2) && !embedded {
            let mut mask = 0;
            unsafe { (basics.get_integerv)(gl::CONTEXT_PROFILE_MASK, &mut mask) };
            profile.compatibility = mask & gl::CONTEXT_COMPATIBILITY_PROFILE_BIT != 0;
        }
        Some(profile)
    }

    pub(crate) fn refine(&mut self, basics: &Basics, extras: &Extras) {
        if self.embedded || self.compatibility || self.at_least(3, 2) || !self.at_least(3, 0) {
            return;
        }
        if self.at_least(3, 1) {
            self.compatibility = extras.has_extension(basics, c"GL_ARB_compatibility");
        } else {
            let mut flags = 0;
            unsafe { (basics.get_integerv)(gl::CONTEXT_FLAGS, &mut flags) };
            self.forward_compatible = flags & gl::CONTEXT_FLAG_FORWARD_COMPATIBLE_BIT != 0;
        }
    }

    pub(crate) fn supported(&self) -> bool {
        !self.embedded && self.at_least(3, 0)
    }

    pub(crate) fn at_least(&self, major: u32, minor: u32) -> bool {
        (self.major, self.minor) >= (major, minor)
    }

    pub(crate) fn has_fixed_function(&self) -> bool {
        self.compatibility || (!self.at_least(3, 1) && !self.forward_compatible)
    }

    pub(crate) fn shader_header(&self) -> &'static str {
        if self.at_least(3, 3) {
            "#version 330 core\n"
        } else if self.at_least(3, 2) {
            "#version 150 core\n"
        } else if self.at_least(3, 1) {
            "#version 140\n"
        } else {
            "#version 130\n"
        }
    }
}
