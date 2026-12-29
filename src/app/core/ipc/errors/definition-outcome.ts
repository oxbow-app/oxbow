/**
 * Where an object stands after its new definition failed (Rust `definitions::DefinitionOutcome`): unchanged, its
 * old definition created again (MySQL), gone because that failed too, or created with the statements after its
 * `CREATE` failing.
 */
export type DefinitionOutcome = 'unchanged' | 'restored' | 'dropped' | 'partial';
