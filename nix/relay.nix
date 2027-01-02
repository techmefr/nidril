# Send a message by the relay a group of variables describes. Needs curl, jq, sed
# and coreutils; `files` names the file of each group.
{ lib, files, host }:
''
  value() { sed -n "s/^$1=//p" "$file" | tail -n 1; }
  quoted() { sed 's/[\\"]/\\&/g' <<<"$1"; }

  # send_mail <group> <to> <subject> <text>: prints how it went, never what opens the relay.
  send_mail() {
    local file host port secure from user password scheme code
    file=$(jq -er --arg name "$1" '.[$name] // empty' ${files}) && [ -r "$file" ] || { echo "no group of this name on this host"; return 1; }
    host=$(value SMTP_HOST) port=$(value SMTP_PORT) secure=$(value SMTP_SECURE) from=$(value SMTP_FROM) user=$(value SMTP_USER) password=$(value SMTP_PASSWORD)
    [[ "$host" =~ ^[A-Za-z0-9.-]+$ && "$from" =~ ^[A-Za-z0-9._+-]+@[A-Za-z0-9.-]+$ ]] || { echo "this group names no relay: it needs SMTP_HOST and SMTP_FROM"; return 1; }
    [[ "''${port:=587}" =~ ^[0-9]{1,5}$ ]] || { echo "SMTP_PORT is not a port"; return 1; }
    case "''${secure:-starttls}" in
      tls) scheme=smtps ;;
      starttls) scheme=smtp ;;
      # In clear, only what stays on this host.
      none) [ "$host" = 127.0.0.1 ] || [ "$host" = localhost ] || { echo "without encryption, only a relay of this host is tried"; return 1; }; scheme=smtp ;;
      *) echo "SMTP_SECURE is tls, starttls or none"; return 1 ;;
    esac
    {
      printf 'url = "%s://%s:%s/%s"\n' "$scheme" "$host" "$port" ${lib.escapeShellArg host}
      printf 'mail-from = "%s"\nmail-rcpt = "%s"\n' "$from" "$2"
      [ "''${secure:-starttls}" = none ] || echo ssl-reqd
      [ -z "$user" ] || printf 'user = "%s:%s"\n' "$(quoted "$user")" "$(quoted "$password")"
    } | curl --silent --max-time 15 --config - --upload-file <(
      printf 'From: <%s>\r\nTo: <%s>\r\nSubject: %s\r\nDate: %s\r\nMessage-ID: <%s@%s>\r\nContent-Type: text/plain; charset=utf-8\r\nAuto-Submitted: auto-generated\r\n\r\n%s\r\n' \
        "$from" "$2" "$3" "$(LC_ALL=C date -R)" "$(date +%s%N)" "''${from#*@}" "$4"
    ) >/dev/null 2>&1
    code=$?
    case "$code" in
      0) echo "the relay took the message for $2"; return 0 ;;
      6) echo "the name of the relay is not known" ;;
      7) echo "nothing answers at this address and port" ;;
      28) echo "the relay did not answer in time" ;;
      35 | 51 | 58 | 60 | 64) echo "no safe connection to the relay: look at its certificate, its port and SMTP_SECURE" ;;
      67) echo "the relay refused the account" ;;
      55 | 56) echo "the relay refused the sender or the recipient" ;;
      *) echo "the relay did not take the message (curl $code)" ;;
    esac
    return 1
  }
''
