use trend::data::{load::parse_str, Kind, Value};

#[test]
fn kubectl_docker_and_ps_whitespace_tables_parse() {
    let kget = "\
NAME                 READY   STATUS             RESTARTS   AGE\n\
api-7f8b9c-x1        1/1     Running            0          4d\n\
api-7f8b9c-x2        1/1     Running            2          4d\n\
worker-5d4c3b-a1     0/1     CrashLoopBackOff   14         2h\n";
    let t = parse_str(kget, "stdin").expect("kubectl get should parse");
    let names: Vec<&str> = t.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["NAME", "READY", "STATUS", "RESTARTS", "AGE"]);
    assert_eq!(t.columns[3].kind, Kind::Number);
    assert_eq!(t.columns[3].values[2], Value::Num(14.0));

    let docker = "\
CONTAINER ID   NAME    CPU %     MEM %\n\
a1b2c3d4e5f6   web     12.34%    0.78%\n\
b2c3d4e5f6a1   api     45.67%    3.12%\n";
    let t2 = parse_str(docker, "stdin").expect("docker stats should parse");
    let names2: Vec<&str> = t2.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names2, ["CONTAINER ID", "NAME", "CPU %", "MEM %"]);
    assert_eq!(t2.columns[2].kind, Kind::Number);
    assert_eq!(t2.columns[2].values[1], Value::Num(45.67));

    let ps = "\
USER PID %CPU %MEM COMMAND\n\
root 1 0.0 0.1 /sbin/launchd\n\
alice 890 42.5 8.1 cargo build --release\n";
    let t3 = parse_str(ps, "stdin").expect("ps should parse");
    let names3: Vec<&str> = t3.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names3, ["USER", "PID", "%CPU", "%MEM", "COMMAND"]);
    assert_eq!(t3.columns[2].values[1], Value::Num(42.5));
    assert_eq!(t3.columns[4].values[1], Value::Text("cargo build --release".into()));
}

#[test]
fn single_column_csv_is_not_split() {
    let t = parse_str("latency\n10\n20\n30\n", "one.csv").unwrap();
    assert_eq!(t.columns.len(), 1);
    assert_eq!(t.columns[0].name, "latency");
}
