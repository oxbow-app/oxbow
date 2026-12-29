/// A connection's name as a folder name every system accepts: the characters a path cannot hold become
/// `-`, and a name that is empty or only dots afterwards becomes `Connection`.
pub fn backup_folder_name(connection_name: &str) -> String {
    let cleaned: String = connection_name
        .chars()
        .map(|character| match character {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            other if other.is_control() => '-',
            other => other,
        })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches('.');
    if trimmed.is_empty() {
        return "Connection".to_owned();
    }
    trimmed.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_name_is_kept() {
        assert_eq!(backup_folder_name("Shop (prod)"), "Shop (prod)");
    }

    #[test]
    fn path_characters_become_dashes() {
        assert_eq!(backup_folder_name("db/eu:5432"), "db-eu-5432");
    }

    #[test]
    fn a_name_that_leaves_nothing_gets_a_stand_in() {
        assert_eq!(backup_folder_name(" .. "), "Connection");
        assert_eq!(backup_folder_name(""), "Connection");
    }
}
