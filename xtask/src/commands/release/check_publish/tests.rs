use serde_json::{Value, json};

use super::validate;

fn package(name: &str, publish: &Value, dependencies: &Value) -> Value {
    json!({
        "name": name,
        "publish": publish,
        "dependencies": dependencies,
    })
}

fn dependency(name: &str, req: &str, kind: &Value) -> Value {
    json!({
        "name": name,
        "req": req,
        "path": format!("/workspace/{name}"),
        "kind": kind,
    })
}

#[test]
fn rejects_unpublished_path_dependency_of_published_package() {
    let metadata = json!({
        "packages": [
            package(
                "gearport-cli",
                &Value::Null,
                &json!([dependency("gearport-ipc", "^0.7.7", &Value::Null)]),
            ),
            package("gearport-ipc", &json!([]), &json!([])),
        ],
    });

    let error = validate(&metadata.to_string()).unwrap_err().to_string();

    assert!(error.contains("`gearport-cli` depends on unpublished path package `gearport-ipc`"));
}

#[test]
fn rejects_path_dependency_without_registry_version() {
    let metadata = json!({
        "packages": [
            package(
                "gearport-ipc",
                &Value::Null,
                &json!([dependency("gearport-core", "*", &Value::Null)]),
            ),
            package("gearport-core", &Value::Null, &json!([])),
        ],
    });

    let error = validate(&metadata.to_string()).unwrap_err().to_string();

    assert!(error.contains(
        "`gearport-ipc` path dependency on `gearport-core` must declare a registry version"
    ));
}

#[test]
fn accepts_publishable_normal_and_build_closure_and_ignores_dev_dependencies() {
    let metadata = json!({
        "packages": [
            package(
                "gearport-cli",
                &Value::Null,
                &json!([
                    dependency("gearport-core", "^0.7.8", &Value::Null),
                    dependency("gearport-build", "^0.7.8", &json!("build")),
                    dependency("gearport-test", "*", &json!("dev")),
                ]),
            ),
            package("gearport-core", &Value::Null, &json!([])),
            package("gearport-build", &Value::Null, &json!([])),
            package("gearport-test", &json!([]), &json!([])),
        ],
    });

    assert_eq!(validate(&metadata.to_string()).unwrap(), 3);
}
