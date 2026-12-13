//! Names admitted by the class filter on the pinned Forge wire protocol.

/// Checks a Java serialization class name without resolving or loading the class.
pub fn is_allowed(name: Option<&str>) -> bool {
    let Some(name) = name else {
        return false;
    };
    let element = name.trim_start_matches('[');
    let class = if element.len() != name.len() && element.len() > 2 {
        element
            .strip_prefix('L')
            .and_then(|element| element.strip_suffix(';'))
            .unwrap_or(element)
    } else {
        element
    };

    if matches!(class, "B" | "C" | "D" | "F" | "I" | "J" | "S" | "Z")
        || class == "java.lang.invoke.SerializedLambda"
        || ["forge.", "java.util.", "com.google.common.collect."]
            .iter()
            .any(|prefix| class.starts_with(prefix))
    {
        return true;
    }

    let Some(simple) = class.strip_prefix("java.lang.") else {
        return false;
    };
    let outer = simple.split_once('$').map_or(simple, |(outer, _)| outer);
    matches!(
        outer,
        "Boolean"
            | "Byte"
            | "Character"
            | "Short"
            | "Integer"
            | "Long"
            | "Float"
            | "Double"
            | "Number"
            | "String"
            | "Enum"
            | "Object"
            | "Void"
            | "StringBuffer"
            | "StringBuilder"
    )
}
