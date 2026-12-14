//! Query normalization shared by the terminal and computer pickers.

pub(super) fn fold(value: &str) -> String {
    if value.is_ascii() {
        return value.to_ascii_lowercase();
    }
    value
        .chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| {
            Some(match c {
                '\u{300}'..='\u{36f}' => return None,
                'ç' => 'c',
                'ğ' => 'g',
                'ı' => 'i',
                'ş' => 's',
                'ä' | 'á' | 'â' | 'à' | 'ã' | 'å' => 'a',
                'é' | 'ë' | 'ê' | 'è' => 'e',
                'í' | 'ï' | 'î' | 'ì' => 'i',
                'ñ' => 'n',
                'ö' | 'ó' | 'ô' | 'ò' | 'õ' => 'o',
                'ü' | 'ú' | 'û' | 'ù' => 'u',
                other => other,
            })
        })
        .collect()
}
