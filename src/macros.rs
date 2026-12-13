#[macro_export]
macro_rules! ok {
    ($($arg:tt)*) => {
        print!("[ \x1b[32mOK\x1b[0m ] {}\n", format_args!($($arg)*))
    };
}

#[macro_export]
macro_rules! info {
    ($($arg:tt)*) => {
        print!("[ \x1b[35mINFO\x1b[0m ] {}\n", format_args!($($arg)*))
    };
}

#[macro_export]
macro_rules! error {
    ($($arg:tt)*) => {
        print!("[ \x1b[31mERROR\x1b[0m ] {}\n", format_args!($($arg)*))
    };
}

#[macro_export]
macro_rules! warn {
    ($($arg:tt)*) => {
        print!("[ \x1b[33mWARN\x1b[0m ] {}\n", format_args!($($arg)*))
    };
}

#[cfg(test)]
mod test {
    #[test]
    fn test_ok() {
        println!("=================");
        ok!("number: {}", 11);
        println!("=================");
        // assert_eq!(true, false)
    }

    #[test]
    fn test_info() {
        println!("=================");
        info!("number: {}", 11);
        println!("=================");
        // assert_eq!(true, false)
    }

    #[test]
    fn test_error() {
        println!("=================");
        error!("number: {}", 11);
        println!("=================");
        // assert_eq!(true, false)
    }

    #[test]
    fn test_warn() {
        println!("=================");
        warn!("number: {}", 11);
        println!("=================");
        // assert_eq!(true, false)
    }
}
