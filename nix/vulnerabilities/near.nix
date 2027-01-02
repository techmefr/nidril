# The addresses that stay on this host or on a private network, as an extended
# regular expression. The whole address is matched: a name that only starts like
# one is outside.
let
  byte = "[0-9]{1,3}";
  host = "localhost|\\[::1]|127(\\.${byte}){3}|10(\\.${byte}){3}|192\\.168(\\.${byte}){2}|172\\.(1[6-9]|2[0-9]|3[01])(\\.${byte}){2}|100\\.(6[4-9]|[7-9][0-9]|1[01][0-9]|12[0-7])(\\.${byte}){2}";
in
"https?://(${host})(:[0-9]+)?(/[^@]*)?"
