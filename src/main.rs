use std::{
    io::{self, Write},
    process, result,
};

mod database;
mod executor;
mod parser;
mod tokenize;
mod value;
mod cursor;

use crate::MetaCommandResult::{MetaCommandSuccess, MetaCommandUnrecognizedCommand};
use crate::database::Database;

enum MetaCommandResult {
    MetaCommandSuccess,
    MetaCommandUnrecognizedCommand,
}

struct InputBuffer {
    buffer: String,
}

impl InputBuffer {
    fn new() -> Self {
        Self {
            buffer: String::new(),
        }
    }

    fn read_input(&mut self) {
        self.buffer.clear();

        let bytes_read = io::stdin()
            .read_line(&mut self.buffer)
            .unwrap_or_else(|err| {
                println!("Error reading input: {}", err);
                process::exit(1);
            });

        if bytes_read == 0 {
            eprintln!("Error reading input");
            process::exit(0);
        }

        let trimmed_len = self.buffer.trim_end_matches(&['\r', '\n'][..]).len();
        self.buffer.truncate(trimmed_len);
    }

    fn close_input_buffer(&mut self) {
        self.buffer.clear();
    }

    fn do_meta_command(&mut self) -> MetaCommandResult {
        if self.buffer == ".exit" {
            self.close_input_buffer();
            process::exit(0);
        } else if self.buffer == ".test" {
            println!("This is a test.");
            return MetaCommandSuccess;
        } else {
            return MetaCommandUnrecognizedCommand;
        }
    }
}

fn print_prompt() {
    print!("db > ");
    io::stdout().flush().unwrap();
}

fn prepare(input: &str) -> Result<Vec<parser::Statement<'_>>, String> {
    let tokens = tokenize::Lexer::new(input).tokenize()?;
    parser::Parser::new(tokens).parse_statements()
}

fn main() {
    let mut input_buffer = InputBuffer::new();
    let mut db = Database::new();

    loop {
        print_prompt();
        input_buffer.read_input();

        if input_buffer.buffer.is_empty() {
            continue;
        }

        if input_buffer.buffer.starts_with('.') {
            match input_buffer.do_meta_command() {
                MetaCommandSuccess => continue,
                MetaCommandUnrecognizedCommand => {
                    println!("Unrecognized command '{}'.", input_buffer.buffer);
                    continue;
                }
            }
        }

        let statements = match prepare(&input_buffer.buffer) {
            Ok(statements) => statements,
            Err(err) => {
                eprintln!("Error: {}", err);
                continue;
            }
        };

        for stmt in &statements {
            match executor::execute_statement(&mut db, stmt) {
                Ok(result) => executor::print_result(&result),
                Err(err) => eprintln!("Error executing statement: {}", err),
            }
        }
    }
}
