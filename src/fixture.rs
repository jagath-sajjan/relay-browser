use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    time::Duration,
};

const INDEX: &str = include_str!("../fixtures/index.html");

fn response(path: &str) -> (&'static str, &'static str, &'static str) {
    match path.split('?').next().unwrap_or_default() {
        "/" => ("200 OK", "text/html", INDEX),
        "/api/rates/standard" => ("200 OK", "application/json", r#"{"amount":8}"#),
        "/api/rates/express" => (
            "503 Service Unavailable",
            "application/json",
            r#"{"error":"Rate unavailable"}"#,
        ),
        _ => ("404 Not Found", "text/plain", "Not found"),
    }
}

fn serve(stream: &mut TcpStream) -> io::Result<()> {
    let timeout = Some(Duration::from_secs(2));
    stream.set_read_timeout(timeout)?;
    stream.set_write_timeout(timeout)?;
    let mut buffer = [0; 8192];
    let mut used = 0;
    while used < buffer.len() {
        let count = stream.read(&mut buffer[used..])?;
        if count == 0 {
            return Ok(());
        }
        used += count;
        let mut headers = [httparse::EMPTY_HEADER; 48];
        let mut request = httparse::Request::new(&mut headers);
        match request.parse(&buffer[..used]) {
            Ok(httparse::Status::Partial) => continue,
            Ok(httparse::Status::Complete(_)) if request.method == Some("GET") => {}
            _ => return Ok(()),
        }
        let (status, mime, body) = response(request.path.unwrap_or_default());
        write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Type: {mime}; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )?;
        break;
    }
    Ok(())
}

pub fn run(port: u16, ready: impl FnOnce(u16)) -> io::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
    ready(listener.local_addr()?.port());
    for connection in listener.incoming() {
        let mut stream = connection?;
        if let Err(error) = serve(&mut stream)
            && !matches!(
                error.kind(),
                io::ErrorKind::WouldBlock
                    | io::ErrorKind::TimedOut
                    | io::ErrorKind::BrokenPipe
                    | io::ErrorKind::ConnectionReset
            )
        {
            eprintln!("Sample request failed: {error}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_express_fails() {
        assert_eq!(response("/api/rates/standard?ref=test").0, "200 OK");
        assert_eq!(
            response("/api/rates/express?ref=test").0,
            "503 Service Unavailable"
        );
        assert_eq!(response("/../../src/main.rs").0, "404 Not Found");
    }
}
