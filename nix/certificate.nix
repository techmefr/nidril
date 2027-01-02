# Serves an address over TLS, with a certificate of security.acme or that of the
# authority of this host.
rec {
  authority = "nidril-authority";
  overTls = name: { forceSSL = true; } // (if name == authority then {
    sslCertificate = "/var/lib/${authority}/served.crt";
    sslCertificateKey = "/var/lib/${authority}/served.key";
  } else { useACMEHost = name; });
}
