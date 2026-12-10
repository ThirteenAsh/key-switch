use crate::{commit_new_key, CommandError, KEYRING_SERVICE};
use secret_service::{
    blocking::{Collection, SecretService},
    EncryptionType, Error,
};
use std::collections::HashMap;
use zbus::DBusError;

const COLLECTION_LABEL: &str = "Key Switch";

pub(crate) fn save_new_key(
    secret_id: &str,
    value: &str,
    save_metadata: impl FnOnce() -> Result<(), String>,
) -> Result<(), CommandError> {
    let service = SecretService::connect(EncryptionType::Dh)
        .map_err(|error| CommandError::from_code(error_code(&error, "KEYRING_UNAVAILABLE")))?;
    let collection = match service.get_default_collection() {
        Ok(collection) => collection,
        // The library returns NoResult when ReadAlias("default") returns "/".
        Err(Error::NoResult) => app_collection(&service).map_err(write_error)?,
        Err(error) => return Err(write_error(error)),
    };
    if collection.is_locked().map_err(write_error)? {
        collection.unlock().map_err(write_error)?;
    }

    // Match keyring's Secret Service attributes so existing Entry lookups find both collections.
    let attributes = HashMap::from([("service", KEYRING_SERVICE), ("username", secret_id)]);
    let item = collection
        .create_item(
            &format!("keyring:{secret_id}@{KEYRING_SERVICE}"),
            attributes,
            value.as_bytes(),
            true,
            "application/octet-stream",
        )
        .map_err(write_error)?;
    commit_new_key(save_metadata, || item.delete().is_ok())
}

fn app_collection<'a>(service: &'a SecretService<'a>) -> Result<Collection<'a>, Error> {
    for collection in service.get_all_collections()? {
        if collection.get_label()? == COLLECTION_LABEL {
            return Ok(collection);
        }
    }
    service.create_collection(COLLECTION_LABEL, "")
}

fn write_error(error: Error) -> CommandError {
    CommandError::from_code(error_code(&error, "KEYRING_WRITE_FAILED"))
}

fn error_code(error: &Error, fallback: &'static str) -> &'static str {
    match error {
        Error::Prompt => "KEYRING_PROMPT_CANCELLED",
        Error::Locked => "KEYRING_ACCESS_DENIED",
        Error::Unavailable | Error::Zbus(zbus::Error::InputOutput(_)) => "KEYRING_UNAVAILABLE",
        Error::Zbus(zbus::Error::MethodError(name, _, _)) => {
            dbus_error_code(name.as_str(), fallback)
        }
        Error::ZbusFdo(error) => dbus_error_code(error.name().as_str(), fallback),
        Error::Zbus(zbus::Error::FDO(error)) => dbus_error_code(error.name().as_str(), fallback),
        _ => fallback,
    }
}

fn dbus_error_code(name: &str, fallback: &'static str) -> &'static str {
    match name {
        "org.freedesktop.DBus.Error.ServiceUnknown"
        | "org.freedesktop.DBus.Error.NameHasNoOwner"
        | "org.freedesktop.DBus.Error.NoReply"
        | "org.freedesktop.DBus.Error.Disconnected"
        | "org.freedesktop.Secret.Error.NoSession" => "KEYRING_UNAVAILABLE",
        "org.freedesktop.DBus.Error.AccessDenied" | "org.freedesktop.Secret.Error.IsLocked" => {
            "KEYRING_ACCESS_DENIED"
        }
        _ => fallback,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_errors_distinguish_cancelled_prompts_and_unavailable_services() {
        let code = |error| error_code(&error, "KEYRING_WRITE_FAILED");
        assert_eq!(code(Error::Prompt), "KEYRING_PROMPT_CANCELLED");
        assert_eq!(code(Error::Locked), "KEYRING_ACCESS_DENIED");
        assert_eq!(
            code(zbus::fdo::Error::ServiceUnknown(String::new()).into()),
            "KEYRING_UNAVAILABLE"
        );
        assert_eq!(
            code(zbus::fdo::Error::AccessDenied(String::new()).into()),
            "KEYRING_ACCESS_DENIED"
        );
        assert_eq!(code(Error::NoResult), "KEYRING_WRITE_FAILED");
    }
}
