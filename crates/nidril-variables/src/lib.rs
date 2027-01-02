//! Variables of applications, set from the console without anyone in between
//! reading them. This part runs as root on the host: it holds the key, opens what
//! was sealed for it, writes the file and restarts the application.

pub mod ends;
pub mod file;
pub mod host;
pub mod seal;
pub mod text;
