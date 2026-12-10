//! Acesso ao Gerenciador de Credenciais do Windows, onde o agy guarda o login.

use std::{io, ptr, slice, thread::sleep, time::Duration};
use windows_sys::Win32::{
    Foundation::ERROR_NOT_FOUND,
    Security::Credentials::{
        CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW,
        CredDeleteW, CredFree, CredReadW, CredWriteW,
    },
};

const ATTEMPTS: u32 = 5;

#[derive(Clone)]
pub struct Credential {
    target: Vec<u16>,
    user: Vec<u16>,
}

impl Credential {
    pub fn new(target: &str, user: &str) -> Self {
        let wide = |text: &str| text.encode_utf16().chain([0]).collect();
        Self {
            target: wide(target),
            user: wide(user),
        }
    }

    /// `None` quando a credencial não existe.
    pub fn read(&self) -> io::Result<Option<Vec<u8>>> {
        let mut credential: *mut CREDENTIALW = ptr::null_mut();
        // SAFETY: `target` termina em zero e o Windows preenche `credential` se der certo.
        if unsafe { CredReadW(self.target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut credential) } == 0 {
            return not_found_or_error().map(|()| None);
        }
        // SAFETY: a credencial é válida até o CredFree; o conteúdo é copiado antes.
        let secret = unsafe {
            let CREDENTIALW {
                CredentialBlob: data,
                CredentialBlobSize: size,
                ..
            } = *credential;
            let secret = if size == 0 {
                Vec::new()
            } else {
                slice::from_raw_parts(data, size as usize).to_vec()
            };
            CredFree(credential.cast());
            secret
        };
        Ok((!secret.is_empty()).then_some(secret))
    }

    pub fn write(&self, secret: &[u8]) -> io::Result<()> {
        self.until_stored(Some(secret), || self.write_once(secret))
    }

    /// Apagar uma credencial que não existe não é erro.
    pub fn delete(&self) -> io::Result<()> {
        self.until_stored(None, || self.delete_once())
    }

    /// Quando outro programa grava credenciais no mesmo instante, o Windows pode
    /// descartar a mudança e ainda assim indicar sucesso. Por isso confere e repete.
    fn until_stored(
        &self,
        expected: Option<&[u8]>,
        change: impl Fn() -> io::Result<()>,
    ) -> io::Result<()> {
        for attempt in 0..ATTEMPTS {
            sleep(Duration::from_millis(20) * attempt);
            change()?;
            if self.read()?.as_deref() == expected {
                return Ok(());
            }
        }
        Err(io::Error::other("o Windows não guardou a mudança no login"))
    }

    fn write_once(&self, secret: &[u8]) -> io::Result<()> {
        if secret.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
            return Err(io::Error::other("o login é grande demais para o Windows"));
        }
        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: self.target.as_ptr().cast_mut(),
            UserName: self.user.as_ptr().cast_mut(),
            CredentialBlob: secret.as_ptr().cast_mut(),
            CredentialBlobSize: secret.len() as u32,
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        // SAFETY: os ponteiros valem durante a chamada e o Windows só lê deles.
        if unsafe { CredWriteW(&credential, 0) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn delete_once(&self) -> io::Result<()> {
        // SAFETY: `target` termina em zero.
        if unsafe { CredDeleteW(self.target.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
            return not_found_or_error();
        }
        Ok(())
    }
}

fn not_found_or_error() -> io::Result<()> {
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(ERROR_NOT_FOUND as i32) {
        Ok(())
    } else {
        Err(error)
    }
}
