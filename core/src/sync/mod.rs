//! Phone sync, which is being rebuilt. What is here only reads: which files count ([`scope`]), Proton Drive's
//! list ([`listing`]), the phone's files ([`phone`]), how the two differ ([`compare`], [`hash`]) and what a
//! failed listing means ([`trouble`]). It starts no program and uses no network. Contract: core/CONTRACT.md.

pub mod compare;
pub mod hash;
pub mod listing;
pub mod phone;
pub mod scope;
pub mod trouble;
