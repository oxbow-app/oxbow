/** Why Oxbow refused a server administration request before sending anything (Rust `admin::AdminRefusal`). */
export type AdminRefusal =
  | 'noServer'
  | 'invalidUserName'
  | 'invalidDatabaseName'
  | 'invalidHost'
  | 'emptyPassword'
  | 'invalidPrivileges'
  | 'unsupportedScope'
  | 'unknownEncoding'
  | 'emptyScope'
  | 'currentDatabase'
  | 'systemDatabase'
  | 'processEnded';
