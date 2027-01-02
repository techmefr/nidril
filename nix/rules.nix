# The shape of a rule over the measures of an application.
let measure = "[a-zA-Z_:][a-zA-Z0-9_:]*(\\{[a-zA-Z_][a-zA-Z0-9_]*=[A-Za-z0-9_./-]+[*]?})?";
in "((rate|average|maximum) ${measure}|share ${measure} of ${measure}) [1-9][0-9]{0,3}m (above|below) [0-9]+([.][0-9]+)?"
