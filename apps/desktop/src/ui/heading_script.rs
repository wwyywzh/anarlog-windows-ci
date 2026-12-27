pub(crate) fn needs_sans(text: &str) -> bool {
    text.contains(|letter| {
        matches!(
            letter,
            '\u{590}'..='\u{109f}'
                | '\u{1780}'..='\u{17ff}'
                | '\u{1ea4}'..='\u{1eb7}'
                | '\u{1ebe}'..='\u{1ec7}'
                | '\u{1ed0}'..='\u{1ee3}'
                | '\u{1ee8}'..='\u{1ef1}'
                | '\u{fb1d}'..='\u{fdff}'
                | '\u{fe70}'..='\u{fefc}'
        )
    })
}
