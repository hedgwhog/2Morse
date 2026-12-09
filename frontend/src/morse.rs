pub const TABLE: &[(char, &str)] = &[
    ('A', ".-"),
    ('B', "-..."),  
    ('C', "-.-."),
    ('D', "-.."),
    ('E', "."),
    ('F', "..-."),
    ('G', "--."),
    ('H', "...."),
    ('I', ".."),
    ('J', ".---"),
    ('K', "-.-"), 
    ('L', ".-.."),
    ('M', "--"),
    ('N', "-."),
    ('O', "---"),
    ('P', ".--."),
    ('Q', "--.-"),
    ('R', ".-."),
    ('S', "..."),
    ('T', "-"),
    ('U', "..-"),
    ('V', "...-"),
    ('W', ".--"),
    ('X', "-..-"),
    ('Y', "-.--"),
    ('Z', "--.."),
    ('0', "-----"),
    ('1', ".----"),
    ('2', "..---"),
    ('3', "...--"),
    ('4', "....-"),
    ('5', "....."),
    ('6', "-...."),
    ('7', "--..."),
    ('8', "---.."),
    ('9', "----."),
    ('.', ".-.-.-"),
    (',', "--..--"),
    ('?', "..--.."),
    ('!', "-.-.--"),
];

// Unknown combination gives nothing
pub fn decode_letter(code: &str) -> Option<char> {
    for (letter, letter_code) in TABLE {
        if *letter_code == code {
            return Some(*letter);
        }
    }
    None
}

// full message becomes readable text
pub fn decode(morse: &str) -> String {
    let mut text = String::new();
    for part in morse.split(' ') {
        if part.is_empty() {
            continue;
        }
        if part == "/" {
            text.push(' ');
        } else {
            text.push(decode_letter(part).unwrap_or('?'));
        }
    }
    text
}
