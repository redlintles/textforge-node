//! The functions a pipeline can call (`<<name args>>`), for adapters that
//! complete or check calls before a pipeline is loaded.

use super::PortableProcessor;
use crate::eval::functions::FUNCTIONS;

impl PortableProcessor {
    /// The names of the functions `<<name args>>` can call, in the order
    /// `docs/functions.md` lists them.
    ///
    /// ```
    /// use textforge::api::portable::PortableProcessor;
    /// let names = PortableProcessor::function_names();
    /// assert_eq!(names.len(), 20);
    /// assert!(names.contains(&"count".to_string()));
    /// ```
    pub fn function_names() -> Vec<String> {
        FUNCTIONS
            .iter()
            .map(|function| function.name().to_string())
            .collect()
    }

    /// How a call to function `name` is written, optional arguments in
    /// brackets (`getpt <pattern> [occurrence]`); `None` when there is no such
    /// function.
    ///
    /// ```
    /// use textforge::api::portable::PortableProcessor;
    /// assert_eq!(
    ///     PortableProcessor::function_signature("getck").as_deref(),
    ///     Some("getck <start> <end>")
    /// );
    /// assert_eq!(PortableProcessor::function_signature("cuont"), None);
    /// ```
    pub fn function_signature(name: &str) -> Option<String> {
        FUNCTIONS
            .iter()
            .find(|function| function.name() == name)
            .map(|function| function.signature().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_function_has_a_signature_that_starts_with_its_name() {
        let names = PortableProcessor::function_names();
        for name in &names {
            let signature = PortableProcessor::function_signature(name).unwrap();
            assert!(signature == *name || signature.starts_with(&format!("{name} ")));
        }
        let documented = include_str!("../../../docs/functions.md");
        for name in names {
            assert!(documented.contains(&format!("`{name}")), "{name}");
        }
    }
}
