# Who sees a preview: the private networks, and who holds a link or a token the
# publisher knows. It is asked at each request, so that what is revoked is closed.
{ lib, networks, hookPort }:
let
  publisher = path: token: ''
    proxy_pass http://127.0.0.1:${toString hookPort}${path};
    proxy_pass_request_headers off;
    proxy_pass_request_body off;
    proxy_set_header Content-Length "";
    proxy_set_header X-Nidril-Preview $preview;
    proxy_set_header X-Nidril-Cookie $cookie_nidril_preview;
    proxy_set_header X-Nidril-Token ${token};
  '';
in
{
  guard = ''
    satisfy any;
    ${lib.concatMapStrings (network: "allow ${network};\n") networks}
    deny all;
    auth_request /.nidril/check;
  '';
  locations = {
    "= /.nidril/check".extraConfig = ''
      internal;
      ${publisher "/access/check" "$http_x_nidril_access"}
    '';
    # The link holds its secret: it stays out of the logs.
    "= /.nidril/open".extraConfig = ''
      access_log off;
      error_log /dev/null crit;
      ${publisher "/access/open" "$arg_token"}
    '';
  };
}
