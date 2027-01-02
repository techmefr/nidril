//! The controller and agent processes, and the few local commands their
//! administrator needs. Nothing here opens a firewall or talks to anyone but
//! the address it is given.

mod access;
mod agent;
mod audit;
mod client;
mod controller;
mod files;
mod identity;
mod operator;
mod recovery;

use std::{env, error::Error, process::ExitCode};

const USAGE: &str = "usage:
  nidril-fleet controller-init <dir>
  nidril-fleet controller-serve <dir> <listen-address>
  nidril-fleet issue <controller-dir> <request-file> <agent> <out-certificate> [<days>]
  nidril-fleet revoke <controller-dir> <agent>
  nidril-fleet submit <controller-dir> <agent> <key> <action>
  nidril-fleet job <controller-dir> <id>
  nidril-fleet cancel <controller-dir> <id>
  nidril-fleet reconcile <controller-dir> <id> <applied|not-applied>
  nidril-fleet agents <controller-dir>
  nidril-fleet place <controller-dir> <agent> <organisation> <project> <environment>
  nidril-fleet protect <controller-dir> <organisation> <environment>
  nidril-fleet unprotect <controller-dir> <organisation> <environment>
  nidril-fleet rule <controller-dir> <principal> <allow|deny> <verb> <organisation>
                    [<project> [<environment> [<host> [<resource>]]]]
  nidril-fleet submit-as <controller-dir> <principal> <agent> <key> <action>
  nidril-fleet operator-keys <dir>
  nidril-fleet operator-add <controller-dir> <request-file> <principal> <out-certificate> <days> [<networks>]
  nidril-fleet operator-revoke <controller-dir> <principal>
  nidril-fleet operators-ending <controller-dir> <days>
  nidril-fleet api <operator-dir> <controller-address> <call> [<json>]
  nidril-fleet client
  nidril-fleet console <operator-dir> <controller-address> [<port>]
  nidril-fleet mcp <operator-dir> <controller-address> [act]
  nidril-fleet publish <operator-dir> <controller-address> <label>
  nidril-fleet doctor <controller-dir> [<controller-address>]
  nidril-fleet backup <controller-dir> <new-dir>
  nidril-fleet restore <backup-dir> <empty-controller-dir>
  nidril-fleet export <controller-dir>
  nidril-fleet audit-verify <controller-dir> [<head-noted-earlier>]
  nidril-fleet audit-export <controller-dir>
  nidril-fleet agent-keys <dir>
  nidril-fleet agent-run <dir> <controller-address> [<executor-socket>]
  nidril-fleet agent-request <dir>
  nidril-fleet agent-move <dir> <certificate> <authority> <controller-address>";

type Outcome = Result<(), Box<dyn Error>>;

fn run(args: &[&str]) -> Outcome {
    match args {
        ["controller-init", dir] => controller::init(dir.as_ref()),
        ["controller-serve", dir, listen] => controller::serve(dir.as_ref(), listen),
        ["issue", dir, request, agent, out] => {
            controller::issue(dir.as_ref(), request.as_ref(), agent, out.as_ref(), None)
        }
        ["issue", dir, request, agent, out, days] => controller::issue(
            dir.as_ref(),
            request.as_ref(),
            agent,
            out.as_ref(),
            Some(days.parse()?),
        ),
        ["revoke", dir, agent] => controller::revoke(dir.as_ref(), agent),
        ["submit", dir, agent, key, action] => controller::submit(dir.as_ref(), agent, key, action),
        ["job", dir, id] => controller::job(dir.as_ref(), id.parse()?),
        ["cancel", dir, id] => controller::cancel(dir.as_ref(), id.parse()?),
        ["reconcile", dir, id, seen] => controller::reconcile(dir.as_ref(), id.parse()?, seen),
        ["agents", dir] => access::agents(dir.as_ref()),
        ["audit-verify", dir] => audit::verify(dir.as_ref(), None),
        ["audit-verify", dir, head] => audit::verify(dir.as_ref(), Some(head)),
        ["audit-export", dir] => audit::export(dir.as_ref()),
        ["place", dir, agent, organisation, project, env] => {
            access::place(dir.as_ref(), agent, organisation, project, env)
        }
        ["protect", dir, organisation, env] => {
            access::protect(dir.as_ref(), organisation, env, true)
        }
        ["unprotect", dir, organisation, env] => {
            access::protect(dir.as_ref(), organisation, env, false)
        }
        ["rule", dir, principal, effect, verb, scope @ ..] => {
            access::rule(dir.as_ref(), principal, effect, verb, scope)
        }
        ["submit-as", dir, principal, agent, key, action] => {
            access::submit_as(dir.as_ref(), principal, agent, key, action)
        }
        ["operator-keys", dir] => operator::keys(dir.as_ref()),
        ["operator-add", dir, request, principal, out, days, ref networks @ ..]
            if networks.len() <= 1 =>
        {
            operator::add(
                dir.as_ref(),
                request.as_ref(),
                principal,
                out.as_ref(),
                days.parse()?,
                networks.first().copied(),
            )
        }
        ["operators-ending", dir, days] => operator::ending(dir.as_ref(), days.parse()?),
        ["operator-revoke", dir, principal] => operator::revoke(dir.as_ref(), principal),
        ["mcp", dir, address] => operator::mcp(dir.as_ref(), address, false),
        ["mcp", dir, address, "act"] => operator::mcp(dir.as_ref(), address, true),
        ["api", dir, address, call] => operator::call(dir.as_ref(), address, call, "{}"),
        ["api", dir, address, call, body] => operator::call(dir.as_ref(), address, call, body),
        ["client"] => client::print(),
        ["publish", dir, address, label] => operator::publish(dir.as_ref(), address, label),
        ["console", dir, address] => operator::console(dir.as_ref(), address, 7480),
        ["console", dir, address, port] => operator::console(dir.as_ref(), address, port.parse()?),
        ["doctor", dir] => recovery::doctor(dir.as_ref(), None),
        ["doctor", dir, address] => recovery::doctor(dir.as_ref(), Some(address)),
        ["backup", dir, out] => recovery::backup(dir.as_ref(), out.as_ref()),
        ["restore", from, dir] => recovery::restore(from.as_ref(), dir.as_ref()),
        ["export", dir] => recovery::export(dir.as_ref()),
        ["agent-keys", dir] => agent::keys(dir.as_ref()),
        ["agent-request", dir] => agent::request(dir.as_ref()),
        ["agent-move", dir, certificate, authority, address] => agent::move_to(
            dir.as_ref(),
            certificate.as_ref(),
            authority.as_ref(),
            address,
        ),
        ["agent-run", dir, address] => agent::run(dir.as_ref(), address, None),
        ["agent-run", dir, address, socket] => agent::run(dir.as_ref(), address, Some(socket)),
        _ => Err(USAGE.into()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
