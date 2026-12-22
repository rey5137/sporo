#![no_std]

pub mod bindings {
    wit_bindgen::generate!({world:"number-tuning",pub_export_macro:true});
}
pub use bindings::*;
impl Gene {
    pub fn address(&self) -> Option<(&str, &str, &str)> {
        let mut parts = self.path.split('.');
        let address = (parts.next()?, parts.next()?, parts.next()?);
        parts.next().is_none().then_some(address)
    }
}

pub fn rule(path: &str) {
    trace(path)
}
