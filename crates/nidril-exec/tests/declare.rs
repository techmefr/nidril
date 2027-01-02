use nidril_exec::{Action, Executor};
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

fn lab(name: &str) -> (PathBuf, Executor) {
    let dir = std::env::temp_dir().join(format!("nidril-declare-{name}-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("declared.json");
    let _ = fs::remove_file(&file);
    let executor = Executor::new([]).unwrap().declaring(file.clone());
    (file, executor)
}

fn run(executor: &Executor, text: &str) -> Result<String, String> {
    executor.execute(&text.parse::<Action>().unwrap())
}

#[test]
fn only_a_plain_declaration_is_an_action() {
    let good = [
        "create site blog https://github.com/me/blog.git main",
        "create node api https://forge.example/me/api main database cache",
        "create database shop",
        "create image wiki docker.io/library/nginx:1.27 80",
        "create image files ghcr.io/me/files:v2 8080 /var/lib/files",
        "create image tables docker.io/me/tables:1 8080 /data memory=1024",
        "create image tables docker.io/me/tables:1 8080 memory=4096",
        "create dockerfile shop https://github.com/me/shop main 3000",
        "create dockerfile shop https://github.com/me/shop main 80 /data",
        "create compose stack https://github.com/me/stack main web 3000",
        "update wiki",
        "route blog www.example.org private",
        "route blog example.org public",
        "open 443",
        "close 443",
        "use probes gatus",
        "join blog",
        "join blog for editors,writers",
        "create group company",
        "create status open",
        "announce open blog",
        "withdraw open blog",
        "share company blog",
        "unshare company blog",
        "leave blog",
        "follow wiki",
        "previews shop on",
        "stages shop 10,50,100 by-hand",
        "stages shop 5,100 60",
        "stages shop off",
        "pages shop 60",
        "pages shop off",
        "images shop 640,1200 75",
        "images shop 640 75,90 img.example.test",
        "images shop off",
        "copies shop 60 /",
        "copies shop 604800 / /blog /docs/v1.2",
        "copies shop off",
        "schedule shop clean-up daily",
        "unschedule shop clean-up",
        "schedule shop clean-up never",
        "schedule shop queue always",
        "suspend shop clean-up",
        "resume shop clean-up",
        "previews shop off",
        "hold wiki",
        "maintain blog on",
        "maintain blog on de retour à 18 h",
        "maintain blog off",
        "before shop migrate",
        "before shop none",
        "proxy shop 50 60",
        "proxy shop none",
        "sleep shop 15",
        "sleep shop off",
        "attach shop ledger",
        "detach shop",
        "recipe shop usual",
        "recipe shop folder=apps/web script=build:web start=serve node=22 watch=apps/web,packages",
        "recipe blog result=.output/public",
        "hook shop cms b4d87524393b45e7793e23f192e6a85a10bae6fb2679e996a7acb8ca60b4c88d",
        "unhook shop cms",
        "create site blog push main",
        "key shop ana ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB",
        "unkey shop ana",
        "create site blog ssh://git@github.com/me/blog.git main",
        "create node api ssh://git@forge.example:2222/me/team/api main database",
        "reader shop new",
        "reader shop none",
        "trust shop ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB",
        "distrust shop",
        "header shop Content-Security-Policy default-src 'self'; img-src *",
        "unheader shop X-Frame-Options",
        "redirect blog www.example.org",
        "unredirect blog www.example.org",
        "measure blog on",
        "audience blog on",
        "forward blog /old /new permanent",
        "forward blog /docs/* /guide/* temporary",
        "forward blog /docs/* / temporary",
        "forward blog /shop/* https://shop.example.org/* permanent",
        "forward blog /shop https://shop.example.org permanent",
        "unforward blog /docs/*",
        "audience blog off",
        "measure blog off",
        "limit blog 60",
        "limit blog none",
        "refuse blog 203.0.113.9",
        "refuse blog 203.0.113.0/24",
        "admit blog 2001:db8::/32",
        "use probes uptime-kuma",
        "use metrics victoriametrics",
        "use signin pocket-id",
        "use signin authelia",
        "use guard fail2ban",
        "use guard crowdsec",
        "use registry distribution",
        "use vault openbao",
        "use files garage",
        "use files versitygw",
        "use logs loki",
        "find nginx connection refused",
        "find nginx GET /a.b",
        "remove blog",
        "declared",
    ];
    for text in good {
        let action: Action = text.parse().unwrap();
        assert_eq!(action.to_string(), text);
    }
    for text in [
        "create site Blog https://github.com/me/blog main",
        "create site blog http://github.com/me/blog main",
        "create site blog https://user@github.com/me/blog main",
        "create site blog https://github.com/me main",
        "create site blog ssh://github.com/me/blog main",
        "create site blog ssh://root@github.com/me/blog main",
        "create site blog ssh://git@-oProxyCommand=x/me/blog main",
        "create site blog ssh://git@forge.example:0/me/blog main",
        "create site blog ssh://git@forge.example:22:22/me/blog main",
        "create site blog ssh://git@forge.example/blog main",
        "create site blog ssh://git@forge.example//me/blog main",
        "create site blog ssh://git@forge.example/me/../blog main",
        "create site blog git@forge.example main",
        "create site blog root@forge.example:me/blog main",
        "create site blog git@forge.example:me/blog;reboot main",
        "reader shop",
        "reader shop again",
        "reader ../shop new",
        "trust shop",
        "trust shop ssh-dss AAAAC3NzaC1lZDI1NTE5AAAAIBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB",
        "trust shop ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIBBBB",
        "trust shop ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB\nB",
        "distrust shop now",
        "create site blog https://github.com/me/blog;reboot main",
        "create site blog https://github.com/me/blog -main",
        "create site blog https://github.com/me/blog main database",
        "create node api https://github.com/me/api main root",
        "create database a-name-that-is-far-too-long",
        "create shell x https://github.com/me/blog main",
        "create image wiki nginx:1.27 80",
        "create image wiki docker.io/library/nginx 80",
        "create image wiki docker.io/library/nginx:-x 80",
        "create image wiki docker.io/../nginx:1 80",
        "create image wiki docker.io/library/nginx:1;reboot 80",
        "create image wiki docker.io/library/nginx:1 0",
        "create image wiki docker.io/library/nginx:1 80 memory=",
        "create image wiki docker.io/library/nginx:1 80 memory=512",
        "create image wiki docker.io/library/nginx:1 80 memory=9999",
        "create image wiki docker.io/library/nginx:1 80 memory=1024 /data",
        "create image wiki docker.io/library/nginx:1 80 memory=1024 memory=1024",
        "create image wiki docker.io/library/nginx:1 +80",
        "create image wiki docker.io/library/nginx:1 70000",
        "create image wiki docker.io/library/nginx:1 80 /",
        "create image wiki docker.io/library/nginx:1 80 /data:/etc",
        "create image wiki docker.io/library/nginx:1 80 /data/../etc",
        "create dockerfile shop https://github.com/me/shop main",
        "create dockerfile shop https://github.com/me/shop main 0",
        "create dockerfile shop http://github.com/me/shop main 80",
        "create dockerfile shop https://github.com/me/shop main 80 /",
        "create dockerfile shop https://github.com/me/shop main 80 /data:/etc",
        "create dockerfile shop https://github.com/me/shop main 80 /data database",
        "create compose stack https://github.com/me/stack main web",
        "create compose stack https://github.com/me/stack main -web 80",
        "create compose stack https://github.com/me/stack main $(id) 80",
        "create compose stack https://github.com/me/stack main web 0",
        "create compose stack https://github.com/me/stack main web 80 /data",
        "update",
        "update wiki now",
        "route blog example.org",
        "route blog example private",
        "route blog Example.org private",
        "route blog example.org open",
        "route blog 10.0.0.1 private",
        "route blog *.example.org private",
        "route blog -a.example.org private",
        "route blog example.org;deny private",
        "route blog example..org private",
        "route blog example.org private now",
        "open",
        "open 0",
        "open 0443",
        "open +443",
        "open 65536",
        "open 80-90",
        "open 443 udp",
        "close all",
        "use probes",
        "use probes nginx",
        "follow",
        "follow wiki now",
        "previews shop",
        "previews shop maybe",
        "stages shop",
        "stages shop 10,50 by-hand",
        "stages shop 100 by-hand",
        "stages shop 0,100 by-hand",
        "stages shop 50,10,100 by-hand",
        "stages shop 010,100 by-hand",
        "stages shop 10,300 by-hand",
        "stages shop 10,100 0",
        "stages shop 10,100 10081",
        "stages shop 10,100 often",
        "stages shop 10,100 5 more",
        "stages ../shop 10,100 5",
        "pages shop",
        "pages shop 0",
        "pages shop 060",
        "pages shop 10081",
        "pages shop 60 more",
        "pages ../shop 60",
        "copies shop",
        "copies shop 60",
        "copies shop 0 /",
        "copies shop 060 /",
        "copies shop 604801 /",
        "copies shop 60 blog",
        "copies shop 60 /blog/",
        "copies shop 60 /blog /blog",
        "copies shop 60 /a/../b",
        "copies shop 60 /a;b",
        "copies shop 60 /a%2fb",
        "copies shop 60 /hooks/git",
        "copies shop 60 /oauth2",
        "copies shop 60 /_nidril/image",
        "copies ../shop 60 /",
        "images shop",
        "images shop 640",
        "images shop 15 75",
        "images shop 3841 75",
        "images shop 640,640 75",
        "images shop 0640 75",
        "images shop 640 0",
        "images shop 640 101",
        "images shop 640 1,2,3,4,5,6",
        "images shop 640 75 localhost",
        "images shop 640 75 127.0.0.1",
        "images shop 640 75 https://img.example.test",
        "images ../shop 640 75",
        "schedule shop clean",
        "schedule shop clean often",
        "schedule shop clean daily now",
        "schedule shop ;reboot daily",
        "schedule shop --help daily",
        "unschedule shop",
        "suspend shop",
        "suspend shop ;reboot",
        "resume shop clean now",
        "previews ../shop on",
        "maintain blog",
        "before shop",
        "proxy shop 50",
        "sleep shop",
        "sleep shop 0",
        "attach shop",
        "recipe shop",
        "recipe shop folder=../other",
        "recipe shop folder=/etc",
        "recipe shop folder=-x",
        "recipe shop folder=a folder=b",
        "recipe shop script=a;b",
        "recipe shop node=8",
        "recipe shop watch=a,,b",
        "recipe shop usual folder=a",
        "hook shop cms",
        "hook shop cms abc",
        "hook shop CMS b4d87524393b45e7793e23f192e6a85a10bae6fb2679e996a7acb8ca60b4c88d",
        "hook shop cms B4D87524393B45E7793E23F192E6A85A10BAE6FB2679E996A7ACB8CA60B4C88D",
        "attach shop ledger other",
        "detach shop ledger",
        "sleep shop 1441",
        "key shop ana ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB",
        "key shop ana ssh-rsa AAAAC3NzaC1lZDI1NTE5AAAAIBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB",
        "key shop ana ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB\"",
        "key shop ana,command=x ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB",
        "key shop ana ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB command",
        "create site blog pushed main",
        "proxy shop 0 60",
        "proxy shop 2049 60",
        "proxy shop 50 3601",
        "proxy shop 050 60",
        "header shop X-Frame-Options",
        "header shop Set-Cookie a=b",
        "header shop content-length 3",
        "header shop X_Y a",
        "header shop X-Y a$host",
        "header shop X-Y a\\",
        "header shop X-Y a\u{e9}",
        "before shop Migrate",
        "before shop a; b",
        "maintain blog off now",
        "maintain ../x on",
        "redirect blog",
        "redirect blog example",
        "redirect blog www.example.org public",
        "redirect blog www.example.org;",
        "measure blog",
        "measure blog yes",
        "audience blog",
        "forward blog /old /new",
        "forward blog /old /new forever",
        "forward blog old /new permanent",
        "forward blog / /new permanent",
        "forward blog /* /new permanent",
        "forward blog /old/ /new permanent",
        "forward blog /old /new/* permanent",
        "forward blog /old //evil.example permanent",
        "forward blog /old http://example.org permanent",
        "forward blog /old https://user@example.org permanent",
        "forward blog /old /$host permanent",
        "forward blog /old /a\";} permanent",
        "forward blog /a/../b /new permanent",
        "forward blog /old /new?x=1 permanent",
        "forward blog /hooks/git /new permanent",
        "forward blog /_nidril/* /new permanent",
        "forward blog /.well-known/* /new permanent",
        "forward blog /oauth2 /new permanent",
        "unforward blog",
        "audience blog yes",
        "measure Blog on",
        "limit blog",
        "limit blog 0",
        "limit blog 060",
        "limit blog 100001",
        "limit blog -1",
        "refuse blog",
        "refuse blog all",
        "refuse blog 0.0.0.0/0",
        "refuse blog 203.0.113.9/24",
        "refuse blog 203.0.113.0/32",
        "refuse blog 203.0.113.0/024",
        "refuse blog 2001:DB8::1",
        "refuse blog ::ffff:203.0.113.9",
        "refuse blog 203.0.113.9;",
        "refuse blog 203.0.113.9 203.0.113.10",
        "join",
        "join blog now",
        "join blog for",
        "join blog for Editors",
        "join blog for editors,",
        "join blog for editors,editors",
        "join blog for a&b",
        "join blog for a b",
        "join blog for a,b,c,d,e,f,g,h,i",
        "leave blog for editors",
        "create group",
        "create status",
        "create status ../open",
        "announce open",
        "announce open blog wiki",
        "withdraw Open blog",
        "create group ../blog",
        "share company",
        "share company blog now",
        "share company@forge blog",
        "join ../blog",
        "use proxy gatus",
        "use metrics gatus",
        "use signin prometheus",
        "find nginx",
        "find ../etc x",
        "find nginx a\"}",
        "find nginx a|b",
        "find nginx a*",
        "find nginx a b c d e f g",
        "use probes prometheus",
        "use probes gatus now",
    ] {
        assert!(text.parse::<Action>().is_err(), "{text}");
    }
}

#[test]
fn declarations_get_their_own_ports_and_names_are_not_reused() {
    let (file, executor) = lab("ports");
    run(
        &executor,
        "create site blog https://github.com/me/blog.git main",
    )
    .unwrap();
    run(
        &executor,
        "create node api https://github.com/me/api main database",
    )
    .unwrap();
    assert!(run(&executor, "create database api").is_err());
    let declared: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(declared["apps"]["blog"]["repository"], "me/blog");
    assert_eq!(declared["apps"]["blog"]["port"], 8600);
    assert_eq!(declared["apps"]["api"]["port"], 8602);
    assert_eq!(declared["apps"]["api"]["database"], true);

    assert_eq!(run(&executor, "declared").unwrap(), "api node\nblog site");
    run(&executor, "remove blog").unwrap();
    assert!(run(&executor, "remove blog").is_err());
    assert_eq!(run(&executor, "declared").unwrap(), "api node");
}

#[test]
fn an_image_is_declared_then_updated_only_when_asked() {
    let (file, executor) = lab("image");
    run(
        &executor,
        "create image wiki docker.io/me/wiki:2 3000 /data",
    )
    .unwrap();
    run(&executor, "create database shop").unwrap();
    let wiki = || {
        let text = fs::read_to_string(&file).unwrap();
        let all: serde_json::Value = serde_json::from_str(&text).unwrap();
        all["apps"]["wiki"].clone()
    };
    assert_eq!(wiki()["image"], "docker.io/me/wiki:2");
    assert_eq!(wiki()["inner"], 3000);
    assert_eq!(wiki()["port"], 8600);
    assert_eq!(wiki()["data"], "/data");
    assert_eq!(wiki()["asked"], 1);
    run(&executor, "update wiki").unwrap();
    assert_eq!(wiki()["asked"], 2);
    assert!(run(&executor, "update shop").is_err());
    assert!(run(&executor, "update absent").is_err());
}

#[test]
fn a_dockerfile_keeps_its_repository_port_and_data() {
    let (file, executor) = lab("dockerfile");
    run(
        &executor,
        "create dockerfile shop https://github.com/me/shop.git main 3000 /data",
    )
    .unwrap();
    let text = fs::read_to_string(&file).unwrap();
    let all: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        all["apps"]["shop"],
        serde_json::json!({
            "kind": "dockerfile",
            "source": "https://github.com/me/shop.git",
            "repository": "me/shop",
            "branch": "main",
            "port": 8600,
            "inner": 3000,
            "data": "/data",
        })
    );
    assert_eq!(run(&executor, "declared").unwrap(), "shop dockerfile");
    assert!(run(&executor, "update shop").is_err());
}

#[test]
fn a_compose_file_says_which_service_answers() {
    let (file, executor) = lab("compose");
    run(
        &executor,
        "create compose stack https://github.com/me/stack main web 3000",
    )
    .unwrap();
    let text = fs::read_to_string(&file).unwrap();
    let all: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(all["apps"]["stack"]["kind"], "compose");
    assert_eq!(all["apps"]["stack"]["repository"], "me/stack");
    assert_eq!(all["apps"]["stack"]["entry"], "web");
    assert_eq!(all["apps"]["stack"]["inner"], 3000);
}

#[test]
fn a_role_goes_from_one_tool_to_another_and_never_takes_the_name_of_an_application() {
    let (_, executor) = lab("brick");
    run(&executor, "use probes gatus").unwrap();
    assert_eq!(run(&executor, "declared").unwrap(), "probes brick gatus");
    run(&executor, "use probes uptime-kuma").unwrap();
    let told = run(&executor, "declared").unwrap();
    assert_eq!(told, "probes brick uptime-kuma");
    assert!(run(&executor, "create database probes").is_err());
    run(&executor, "remove probes").unwrap();
    run(&executor, "create database probes").unwrap();
    assert!(run(&executor, "use probes gatus").is_err());
}

#[test]
fn an_address_is_given_once_and_opened_only_where_the_host_allows_it() {
    let (file, closed) = lab("route");
    run(&closed, "create site blog https://github.com/me/blog main").unwrap();
    run(&closed, "create database shop").unwrap();
    run(&closed, "create image wiki docker.io/me/wiki:2 3000").unwrap();
    run(&closed, "route blog www.example.org private").unwrap();
    let told = run(&closed, "declared").unwrap();
    assert!(
        told.ends_with("\nroute=blog www.example.org private"),
        "{told}"
    );

    assert!(run(&closed, "route wiki www.example.org private").is_err());
    assert!(run(&closed, "route shop db.example.org private").is_err());
    assert!(run(&closed, "route absent a.example.org private").is_err());
    let before = fs::read_to_string(&file).unwrap();
    assert!(run(&closed, "route blog www.example.org public").is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), before);

    let open = Executor::new([]).unwrap().declaring(file).publishing();
    run(&open, "route blog www.example.org public").unwrap();
    let told = run(&open, "capabilities").unwrap();
    assert!(
        told.contains(
            "remove,route,limit,refuse,previews,schedule,stages,pages,images,copies,share,measure,redirect,maintain,before,after,proxy,sleep,attach,hook,recipe,suspend,audience,announce,forward,label,warn,mount,cache,scrape,rule,indicate,protect,borrow,reach,path,unroute,clone,public\n"
        ),
        "{told}"
    );
    let told = run(&open, "declared").unwrap();
    assert!(told.contains("route=blog www.example.org public"), "{told}");
}

#[test]
fn a_port_is_opened_only_when_listed_and_closed_only_when_opened_from_here() {
    let (file, none) = lab("firewall");
    assert!(run(&none, "open 443").is_err());
    assert!(!file.exists());
    assert!(!run(&none, "capabilities").unwrap().contains("open"));

    let host = Executor::new([]).unwrap().declaring(file.clone());
    let host = host.opening("80,443").unwrap();
    assert!(run(&host, "capabilities").unwrap().contains(",open\n"));
    assert!(run(&host, "open 22").is_err());
    assert!(run(&host, "close 22").is_err());
    run(&host, "open 443").unwrap();
    run(&host, "open 80").unwrap();
    assert!(run(&host, "open 80").is_err());
    let text = fs::read_to_string(&file).unwrap();
    let kept: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        kept["apps"]["firewall"]["ports"],
        serde_json::json!([80, 443])
    );
    assert_eq!(run(&host, "declared").unwrap(), "");

    run(&none, "close 443").unwrap();
    run(&host, "close 80").unwrap();
    assert!(run(&host, "close 80").is_err());
    run(&host, "create database firewall").unwrap();
    assert!(run(&host, "open 80").is_err());
    for bad in ["", "80,", "ssh", "0"] {
        assert!(Executor::new([]).unwrap().opening(bad).is_err(), "{bad}");
    }
}

#[test]
fn an_application_asks_for_the_sign_in_only_where_there_is_one_and_never_loses_it_by_surprise() {
    let (file, none) = lab("join");
    run(&none, "create site blog https://github.com/me/blog main").unwrap();
    run(&none, "create database shop").unwrap();
    assert!(run(&none, "join blog").is_err());

    let host = Executor::new([]).unwrap().declaring(file.clone());
    let host = host.joined(file.with_file_name("report"));
    assert!(run(&host, "capabilities").unwrap().contains(",join"));
    run(&host, "use signin pocket-id").unwrap();
    assert!(run(&host, "leave blog").is_err());
    run(&host, "join blog").unwrap();
    assert!(run(&host, "join blog").is_err());
    assert!(run(&host, "join shop").is_err());
    assert!(run(&host, "join absent").is_err());
    assert!(run(&host, "declared").unwrap().ends_with("\njoin=blog"));
    run(&host, "route blog www.example.org private").unwrap();
    assert!(run(&host, "declared").unwrap().ends_with("\njoin=blog"));
    assert!(run(&host, "remove signin").is_err());
    assert!(run(&none, "remove signin").is_err());
    run(&none, "leave blog").unwrap();
    run(&host, "remove signin").unwrap();
}

#[test]
fn what_a_visitor_may_do_is_kept_and_told_for_each_application() {
    let (file, host) = lab("limit");
    run(&host, "create site blog https://github.com/me/blog main").unwrap();
    run(&host, "create database shop").unwrap();
    assert!(run(&host, "limit shop 10").is_err());
    assert!(run(&host, "refuse absent 203.0.113.9").is_err());
    assert!(run(&host, "limit blog none").is_err());

    assert!(run(&host, "measure shop on").is_err());
    assert!(run(&host, "measure blog off").is_err());
    run(&host, "measure blog on").unwrap();
    assert!(run(&host, "measure blog on").is_err());
    assert!(run(&host, "declared").unwrap().contains("\nmeasured=blog"));
    run(&host, "measure blog off").unwrap();
    assert!(run(&host, "audience blog off").is_err());
    run(&host, "audience blog on").unwrap();
    assert!(run(&host, "declared").unwrap().contains("\naudience=blog"));
    run(&host, "audience blog off").unwrap();
    assert!(!run(&host, "declared").unwrap().contains("measured"));

    run(&host, "limit blog 60").unwrap();
    assert!(run(&host, "limit blog 60").is_err());
    run(&host, "refuse blog 203.0.113.9").unwrap();
    run(&host, "refuse blog 2001:db8::/32").unwrap();
    assert!(run(&host, "refuse blog 203.0.113.9").is_err());
    run(&host, "route blog www.example.org private").unwrap();
    assert!(run(&host, "declared")
        .unwrap()
        .ends_with("\nlimit=blog 60\nrefused=blog 203.0.113.9\nrefused=blog 2001:db8::/32"));

    run(&host, "admit blog 203.0.113.9").unwrap();
    assert!(run(&host, "admit blog 203.0.113.9").is_err());
    run(&host, "limit blog none").unwrap();
    assert!(run(&host, "declared")
        .unwrap()
        .ends_with("private\nrefused=blog 2001:db8::/32"));
    assert!(!fs::read_to_string(file).unwrap().contains("203.0.113.9"));
}

#[test]
fn an_image_is_followed_only_where_there_is_a_backup() {
    let (file, without) = lab("follow");
    run(&without, "create image wiki docker.io/me/wiki:2 3000 /data").unwrap();
    run(&without, "create site blog https://github.com/me/blog main").unwrap();
    assert!(run(&without, "follow wiki").is_err());
    assert!(!run(&without, "capabilities").unwrap().contains("follow"));

    let report = file.with_file_name("report");
    let host = Executor::new([]).unwrap().declaring(file).saved(report);
    assert!(run(&host, "capabilities").unwrap().contains(",follow"));
    run(&host, "follow wiki").unwrap();
    assert!(run(&host, "follow wiki").is_err());
    assert!(run(&host, "follow blog").is_err());
    run(&host, "update wiki").unwrap();
    assert!(run(&host, "declared").unwrap().contains("\nfollow=wiki"));
    run(&without, "hold wiki").unwrap();
    assert!(!run(&host, "declared").unwrap().contains("follow="));
}

#[test]
fn a_host_that_did_not_ask_for_it_declares_nothing() {
    let executor = Executor::new([]).unwrap();
    assert!(run(&executor, "create database shop").is_err());
}

#[test]
fn a_host_says_whether_it_takes_declarations() {
    let (_, open) = lab("capabilities");
    let told = run(&open, "capabilities").unwrap();
    assert!(told.contains(
        "changes=rollback,create,update,remove,route,limit,refuse,previews,schedule,stages,pages,images,copies,share,measure,redirect,maintain,before,after,proxy,sleep,attach,hook,recipe,suspend,audience,announce,forward,label,warn,mount,cache,scrape,rule,indicate,protect,borrow,reach,path,unroute,clone\n"
    ));
    let closed = Executor::new([]).unwrap();
    let told = run(&closed, "capabilities").unwrap();
    assert!(told.contains("changes=rollback\n"));
}

#[test]
fn branches_are_shown_beside_what_can_show_them_and_take_a_port_of_their_own() {
    let (file, host) = lab("previews");
    run(&host, "create node shop https://github.com/me/shop main").unwrap();
    run(&host, "create image wiki docker.io/library/wiki:1 8080").unwrap();
    run(
        &host,
        "create site my--blog https://github.com/me/blog main",
    )
    .unwrap();
    assert!(run(&host, "previews wiki on").is_err());
    assert!(run(&host, "previews absent on").is_err());
    assert!(run(&host, "previews my--blog on").is_err());
    assert!(run(&host, "previews shop off").is_err());
    run(&host, "previews shop on").unwrap();
    assert!(run(&host, "previews shop on").is_err());
    assert!(run(&host, "declared").unwrap().contains("\npreviews=shop"));
    run(&host, "create node api https://github.com/me/api main").unwrap();
    let text = fs::read_to_string(&file).unwrap();
    let apps: serde_json::Value = serde_json::from_str(&text).unwrap();
    let of = |name: &str, key: &str| apps["apps"][name][key].as_u64().unwrap();
    assert!(of("shop", "previews") > of("my--blog", "port") + 1);
    assert!(of("api", "port") > of("shop", "previews"));
    run(&host, "previews shop off").unwrap();
    assert!(!run(&host, "declared").unwrap().contains("previews="));
    run(
        &host,
        "create dockerfile box https://github.com/me/box main 3000",
    )
    .unwrap();
    run(
        &host,
        "create compose stack https://github.com/me/stack main web 3000",
    )
    .unwrap();
    run(&host, "previews box on").unwrap();
    assert!(run(&host, "declared").unwrap().contains("\npreviews=box"));
    run(&host, "previews stack on").unwrap();
    let told = run(&host, "declared").unwrap();
    assert!(told.contains("\npreviews=stack"), "{told}");
}

#[test]
fn only_previews_that_hold_a_release_are_told() {
    let (file, host) = lab("shown");
    assert!(!run(&host, "capabilities").unwrap().contains("previews=on"));
    assert_eq!(run(&host, "previews").unwrap(), "");
    let shown = file.with_file_name("shown");
    for name in ["feat-x/current", "empty", "Odd name/current"] {
        fs::create_dir_all(shown.join(name)).unwrap();
    }
    let place = format!("shop={}=https://*--shop.example.org", shown.display());
    let host = Executor::new([]).unwrap().previewing(&place).unwrap();
    assert!(run(&host, "capabilities").unwrap().ends_with("previews=on"));
    assert_eq!(
        run(&host, "previews").unwrap(),
        "shop feat-x https://feat-x--shop.example.org"
    );
    assert!(Executor::new([])
        .unwrap()
        .previewing("shop=/x=https://a")
        .is_err());
}

#[test]
fn a_script_of_a_node_application_is_run_at_a_known_pace_until_it_is_not() {
    let (file, host) = lab("schedule");
    run(&host, "create node shop https://github.com/me/shop main").unwrap();
    run(&host, "create site blog https://github.com/me/blog main").unwrap();
    assert!(run(&host, "schedule blog clean daily").is_err());
    assert!(run(&host, "unschedule shop clean").is_err());
    run(&host, "schedule shop clean daily").unwrap();
    // Nothing reads a list that is not one.
    assert!(!fs::read_to_string(&file).unwrap().contains("null"));
    assert!(run(&host, "schedule shop clean daily").is_err());
    run(&host, "schedule shop clean hourly").unwrap();
    let told = run(&host, "declared").unwrap();
    assert!(told.contains("\nschedule=shop clean hourly"), "{told}");
    assert!(!told.contains("daily"));
    for number in 1..20 {
        run(&host, &format!("schedule shop task-{number} weekly")).unwrap();
    }
    assert!(run(&host, "schedule shop one-more weekly").is_err());
    run(&host, "unschedule shop clean").unwrap();
    assert!(!run(&host, "declared").unwrap().contains(" clean "));
}

#[test]
fn only_a_node_application_shows_its_releases_by_steps() {
    let (file, host) = lab("stages");
    run(&host, "create site blog https://forge.test/me/blog main").unwrap();
    run(&host, "create node shop https://forge.test/me/shop main").unwrap();
    for refused in [
        "stages blog 10,100 by-hand",
        "stages absent 10,100 by-hand",
        "stages shop off",
    ] {
        assert!(run(&host, refused).is_err(), "{refused}");
    }
    run(&host, "stages shop 10,50,100 60").unwrap();
    assert!(run(&host, "stages shop 10,50,100 60").is_err());
    let declared = run(&host, "declared").unwrap();
    assert!(
        declared.contains("\nstages=shop 10,50,100 60"),
        "{declared}"
    );
    let port = || {
        let text = std::fs::read_to_string(&file).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        let apps = &value["apps"];
        let port = apps["shop"]["stages"]["port"].as_u64().unwrap();
        assert!(port > apps["shop"]["port"].as_u64().unwrap() + 1);
        port
    };
    let first = port();
    // Other steps keep the port: what runs there is not moved.
    run(&host, "stages shop 20,100 by-hand").unwrap();
    assert_eq!(port(), first);
    let declared = run(&host, "declared").unwrap();
    assert!(
        declared.contains("\nstages=shop 20,100 by-hand"),
        "{declared}"
    );
    run(&host, "previews shop on").unwrap();
    run(&host, "create node api https://forge.test/me/api main").unwrap();
    run(&host, "stages shop off").unwrap();
    assert!(!run(&host, "declared").unwrap().contains("stages="));
}

#[test]
fn a_rollout_is_followed_and_asked_to_its_publisher_alone() {
    let (file, host) = lab("desk");
    let sha = "a".repeat(40);
    assert!(run(&host, "stages").is_err());
    assert!(run(&host, &format!("abandon shop {sha}")).is_err());
    assert!(!run(&host, "capabilities").unwrap().contains("stages=on"));

    let desk = file.with_file_name("desk");
    for directory in ["drafts", "inbox", "done"] {
        std::fs::create_dir_all(desk.join(directory)).unwrap();
    }
    let host = host
        .staging(&format!("shop={}", desk.display()))
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(run(&host, "capabilities").unwrap().ends_with("stages=on"));
    assert_eq!(run(&host, "stages").unwrap(), "shop state=unread");
    std::fs::write(desk.join("status"), "state=idle steps=10,100\nmore\n").unwrap();
    assert_eq!(
        run(&host, "stages").unwrap(),
        "shop state=idle steps=10,100"
    );

    for bad in [
        format!("advance shop {sha}"),
        format!("advance shop {sha} 0"),
        format!("advance shop {sha} 101"),
        "advance shop HEAD 10".into(),
        format!("abandon ../shop {sha}"),
        format!("abandon shop {sha} now"),
    ] {
        assert!(bad.parse::<nidril_exec::Action>().is_err(), "{bad}");
    }
    let publisher = desk.clone();
    let answering = std::thread::spawn(move || loop {
        let asked = std::fs::read_dir(publisher.join("inbox")).unwrap().next();
        if let Some(asked) = asked {
            let asked = asked.unwrap();
            let text = std::fs::read_to_string(asked.path()).unwrap();
            let done = publisher.join("done").join(asked.file_name());
            std::fs::write(publisher.join("answer"), "ok\nasked, job 4\n").unwrap();
            std::fs::rename(publisher.join("answer"), done).unwrap();
            return text;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    });
    let request = format!("advance shop {sha} 10");
    assert_eq!(run(&host, &request).unwrap(), "asked, job 4");
    assert_eq!(answering.join().unwrap(), format!("{request}\n"));
    assert!(run(&host, &format!("advance other {sha} 10")).is_err());
}

#[test]
fn only_a_node_application_keeps_its_open_pages() {
    let (file, host) = lab("pages");
    run(&host, "create site blog https://forge.test/me/blog main").unwrap();
    run(&host, "create node shop https://forge.test/me/shop main").unwrap();
    for refused in ["pages blog 60", "pages absent 60", "pages shop off"] {
        assert!(run(&host, refused).is_err(), "{refused}");
    }
    run(&host, "stages shop 10,100 by-hand").unwrap();
    run(&host, "pages shop 60").unwrap();
    assert!(run(&host, "pages shop 60").is_err());
    let ports = || {
        let text = std::fs::read_to_string(&file).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        let shop = &value["apps"]["shop"];
        [
            &shop["port"],
            &shop["stages"]["port"],
            &shop["pages"]["port"],
        ]
        .map(|port| port.as_u64().unwrap())
    };
    let first = ports();
    assert!(first[0] + 1 < first[1] && first[1] < first[2], "{first:?}");
    run(&host, "pages shop 30").unwrap();
    assert_eq!(ports(), first);
    assert!(run(&host, "declared").unwrap().contains("\npages=shop 30"));
    run(&host, "pages shop off").unwrap();
    assert!(!run(&host, "declared").unwrap().contains("pages="));
}

#[test]
fn an_old_release_is_told_and_dropped_only_where_pages_are_kept() {
    let (file, host) = lab("kept");
    let drop = format!("drop shop {}", "a".repeat(40));
    let desk = file.with_file_name("desk");
    std::fs::create_dir_all(&desk).unwrap();
    std::fs::write(desk.join("pages"), "state=idle minutes=60 at=5\n").unwrap();
    // Steps alone give no way to what is kept.
    let host = host
        .staging(&format!("shop={}", desk.display()))
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(run(&host, "pages").is_err() && run(&host, &drop).is_err());
    assert!(!run(&host, "capabilities").unwrap().contains("pages=on"));
    let host = host
        .keeping_pages(&format!("shop={}", desk.display()))
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(run(&host, "capabilities").unwrap().ends_with("pages=on"));
    assert_eq!(
        run(&host, "pages").unwrap(),
        "shop state=idle minutes=60 at=5"
    );
    for bad in ["drop shop", "drop shop HEAD", "drop ../shop aaaaaaaa"] {
        assert!(bad.parse::<nidril_exec::Action>().is_err(), "{bad}");
    }
}

#[test]
fn images_are_resized_for_what_is_built_here_within_what_is_said() {
    let (file, host) = lab("images");
    run(&host, "create site blog https://forge.test/me/blog main").unwrap();
    run(&host, "create node shop https://forge.test/me/shop main").unwrap();
    run(&host, "create database notes").unwrap();
    for refused in [
        "images notes 640 75",
        "images absent 640 75",
        "images shop off",
    ] {
        assert!(run(&host, refused).is_err(), "{refused}");
    }
    run(&host, "pages shop 60").unwrap();
    run(&host, "images shop 640,1200 75,90 img.example.test").unwrap();
    assert!(run(&host, "images shop 640,1200 75,90 img.example.test").is_err());
    run(&host, "images blog 640 75").unwrap();
    let declared = run(&host, "declared").unwrap();
    for line in [
        "\nimages=shop 640,1200 75,90 img.example.test\n",
        "\nimages=blog 640 75\n",
    ] {
        assert!(format!("{declared}\n").contains(line), "{declared}");
    }
    let text = std::fs::read_to_string(&file).unwrap();
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    let apps = &value["apps"];
    let mut ports: Vec<u64> = [
        &apps["blog"]["port"],
        &apps["shop"]["port"],
        &apps["shop"]["pages"]["port"],
        &apps["shop"]["images"]["port"],
        &apps["blog"]["images"]["port"],
    ]
    .iter()
    .map(|port| port.as_u64().unwrap())
    .collect();
    ports.sort_unstable();
    // Each application also takes the port after its own.
    assert!(
        ports.windows(2).all(|pair| pair[1] >= pair[0] + 2),
        "{ports:?}"
    );
    run(&host, "images shop off").unwrap();
    assert!(!run(&host, "declared").unwrap().contains("images=shop"));
}

#[test]
fn copies_of_pages_are_kept_for_an_application_built_here() {
    let (file, host) = lab("copies");
    run(&host, "create site blog https://forge.test/me/blog main").unwrap();
    run(&host, "create node shop https://forge.test/me/shop main").unwrap();
    for refused in ["copies blog 60 /", "copies absent 60 /", "copies shop off"] {
        assert!(run(&host, refused).is_err(), "{refused}");
    }
    run(&host, "images shop 640 75").unwrap();
    run(&host, "copies shop 60 / /blog").unwrap();
    assert!(run(&host, "copies shop 60 / /blog").is_err());
    let read = || -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap()
    };
    let kept = read()["apps"]["shop"].clone();
    assert!(kept["copies"]["port"].as_u64() > kept["images"]["port"].as_u64());
    run(&host, "copies shop 300 /").unwrap();
    assert_eq!(
        read()["apps"]["shop"]["copies"]["port"],
        kept["copies"]["port"]
    );
    let declared = run(&host, "declared").unwrap();
    assert!(
        format!("{declared}\n").contains("\ncopies=shop 300 /\n"),
        "{declared}"
    );

    // A page is asked for at the desk of its publisher, where there is one.
    let desk = file.with_file_name("desk");
    std::fs::create_dir_all(&desk).unwrap();
    std::fs::write(
        desk.join("copies"),
        "state=good seconds=300 made=2 failing=0 at=5\n",
    )
    .unwrap();
    assert!(run(&host, "copies").is_err() && run(&host, "refresh shop /").is_err());
    let host = host
        .copying_pages(&format!("shop={}", desk.display()))
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(run(&host, "capabilities").unwrap().ends_with("copies=on"));
    assert_eq!(
        run(&host, "copies").unwrap(),
        "shop state=good seconds=300 made=2 failing=0 at=5"
    );
    for bad in [
        "refresh shop",
        "refresh shop blog",
        "refresh ../shop /",
        "refresh shop / /b",
    ] {
        assert!(bad.parse::<nidril_exec::Action>().is_err(), "{bad}");
    }
    run(&host, "copies shop off").unwrap();
    assert!(!run(&host, "declared").unwrap().contains("copies=shop"));
}

#[test]
fn a_path_is_sent_elsewhere_once() {
    let (_, host) = lab("moved-paths");
    run(&host, "create site blog https://github.com/me/blog main").unwrap();
    run(&host, "create database notes").unwrap();
    run(&host, "forward blog /old /new permanent").unwrap();
    assert!(run(&host, "forward blog /old /new permanent").is_err());
    run(&host, "forward blog /docs/* /guide/* temporary").unwrap();
    for line in [
        "forward notes /old /new permanent",
        "forward blog /new /old permanent",
        "forward blog /a /old permanent",
        "forward blog /a /docs/start permanent",
        "forward blog /guide/* /else permanent",
        "forward blog /loop/* /loop/again permanent",
        "unforward blog /absent",
    ] {
        assert!(run(&host, line).is_err(), "{line}");
    }
    // A name that only starts the same is another path.
    run(&host, "forward blog /guides /guide/all permanent").unwrap();
    run(&host, "forward blog /old https://example.org/old temporary").unwrap();
    let told = run(&host, "declared").unwrap();
    assert!(
        told.contains("\nmoved=blog /old https://example.org/old temporary"),
        "{told}"
    );
    assert!(told.contains("\nmoved=blog /docs/* /guide/* temporary"));
    run(&host, "unforward blog /docs/*").unwrap();
    assert!(!run(&host, "declared").unwrap().contains("/docs"));
}

#[test]
fn a_status_page_shows_the_applications_chosen_for_it() {
    let (file, host) = lab("status-pages");
    for line in [
        "create status open",
        "create node shop https://github.com/me/shop main",
        "create site blog https://github.com/me/blog main",
        "create database notes",
    ] {
        run(&host, line).unwrap();
    }
    run(&host, "create group former").unwrap();
    run(&host, "remove former").unwrap();
    assert!(!fs::read_to_string(file).unwrap().contains("null"));
    assert!(run(&host, "announce absent shop").is_err());
    assert!(run(&host, "announce shop blog").is_err());
    assert!(run(&host, "announce open notes").is_err());
    assert!(run(&host, "announce open open").is_err());
    assert!(run(&host, "withdraw open shop").is_err());
    run(&host, "sleep shop 15").unwrap();
    assert!(run(&host, "announce open shop").is_err());
    run(&host, "sleep shop off").unwrap();
    run(&host, "announce open shop").unwrap();
    run(&host, "announce open blog").unwrap();
    assert!(run(&host, "announce open blog").is_err());
    assert!(run(&host, "sleep shop 15").is_err());

    // It has an address like an application, and nothing else of one.
    run(&host, "route open status.example.org private").unwrap();
    assert!(run(&host, "route shop status.example.org private").is_err());
    assert!(run(&host, "measure open on").is_err());
    let told = run(&host, "declared").unwrap();
    assert!(told.contains("open status\n"), "{told}");
    assert!(told.contains("\nroute=open status.example.org private"));
    assert!(told.contains("\nshown=open shop\nshown=open blog"));

    run(&host, "remove blog").unwrap();
    run(&host, "withdraw open shop").unwrap();
    assert!(!run(&host, "declared").unwrap().contains("shown="));
    run(&host, "remove open").unwrap();
}

#[test]
fn a_group_of_variables_is_given_in_order_to_those_who_take_it() {
    let (file, host) = lab("groups");
    for line in [
        "create group company",
        "create group staging",
        "create node shop https://github.com/me/shop main",
        "create site blog https://github.com/me/blog main",
    ] {
        run(&host, line).unwrap();
    }
    assert!(run(&host, "create group shop").is_err());
    assert!(run(&host, "share absent shop").is_err());
    assert!(run(&host, "share shop shop").is_err());
    // A static site is built with them. A group takes none from another.
    run(&host, "share company blog").unwrap();
    run(&host, "unshare company blog").unwrap();
    run(&host, "create database data").unwrap();
    assert!(run(&host, "share company data").is_err());
    run(&host, "remove data").unwrap();
    assert!(run(&host, "share company staging").is_err());
    run(&host, "share company shop").unwrap();
    run(&host, "share staging shop").unwrap();
    assert!(run(&host, "share company shop").is_err());
    let told = run(&host, "declared").unwrap();
    assert!(told.contains("company group\n"), "{told}");
    assert!(
        told.ends_with("\nshare=shop company\nshare=shop staging"),
        "{told}"
    );
    assert!(run(&host, "remove company").is_err());
    run(&host, "unshare company shop").unwrap();
    assert!(run(&host, "unshare company shop").is_err());
    run(&host, "remove company").unwrap();
    let written = fs::read_to_string(file).unwrap();
    assert!(written.contains("\"groups\":[\"staging\"]"), "{written}");
}

#[test]
fn other_addresses_are_sent_to_the_one_of_the_application() {
    let (file, host) = lab("redirect");
    run(&host, "create site blog https://github.com/me/blog main").unwrap();
    run(&host, "create site shop https://github.com/me/shop main").unwrap();
    run(&host, "create database data").unwrap();
    run(&host, "route blog example.org private").unwrap();
    assert!(run(&host, "redirect data www.example.org").is_err());
    assert!(run(&host, "redirect absent www.example.org").is_err());
    assert!(run(&host, "unredirect blog www.example.org").is_err());

    run(&host, "redirect blog www.example.org").unwrap();
    for taken in [
        "redirect blog www.example.org",
        "redirect shop www.example.org",
        "redirect shop example.org",
        "redirect blog example.org",
        "route shop www.example.org private",
        "route blog www.example.org private",
    ] {
        assert!(run(&host, taken).is_err(), "{taken}");
    }
    assert!(run(&host, "declared")
        .unwrap()
        .contains("\nredirect=blog www.example.org"));

    run(&host, "unredirect blog www.example.org").unwrap();
    run(&host, "redirect shop www.example.org").unwrap();
    for number in 1..20 {
        run(&host, &format!("redirect shop a{number}.example.org")).unwrap();
    }
    assert!(run(&host, "redirect shop a20.example.org").is_err());
    run(&host, "remove shop").unwrap();
    run(&host, "redirect blog www.example.org").unwrap();
    drop(file);
}

#[test]
fn an_application_is_closed_for_a_while_with_a_few_words() {
    let (file, host) = lab("maintain");
    run(&host, "create site blog https://forge.test/me/blog main").unwrap();
    run(&host, "create database data").unwrap();
    assert!(run(&host, "maintain data on").is_err());
    assert!(run(&host, "maintain absent on").is_err());
    assert!(run(&host, "maintain blog off").is_err());
    run(&host, "maintain blog on").unwrap();
    assert!(run(&host, "maintain blog on").is_err());
    assert!(format!("{}\n", run(&host, "declared").unwrap()).contains("\nmaintenance=blog\n"));
    run(&host, "maintain blog on back at 6 <b>pm</b>").unwrap();
    assert!(run(&host, "declared")
        .unwrap()
        .contains("\nmaintenance=blog back at 6 <b>pm</b>"));
    run(&host, "maintain blog off").unwrap();
    assert!(!run(&host, "declared").unwrap().contains("maintenance"));
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn a_node_application_has_one_task_before_its_releases_and_one_after() {
    let (file, host) = lab("before");
    run(&host, "create site blog https://forge.test/me/blog main").unwrap();
    run(&host, "create node shop https://forge.test/me/shop main").unwrap();
    assert!(run(&host, "before blog migrate").is_err());
    assert!(run(&host, "before shop none").is_err());
    run(&host, "before shop migrate").unwrap();
    assert!(run(&host, "before shop migrate").is_err());
    assert!(run(&host, "declared")
        .unwrap()
        .contains("\nbefore=shop migrate"));
    run(&host, "before shop none").unwrap();
    assert!(!run(&host, "declared").unwrap().contains("before="));
    assert!(run(&host, "after blog warm").is_err());
    assert!(run(&host, "after shop none").is_err());
    assert!("after shop warm; id".parse::<Action>().is_err());
    run(&host, "after shop warm").unwrap();
    assert!(run(&host, "after shop warm").is_err());
    let told = run(&host, "declared").unwrap();
    assert!(told.contains("\nafter=shop warm") && !told.contains("before="));
    run(&host, "after shop none").unwrap();
    assert!(!run(&host, "declared").unwrap().contains("after="));
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn an_application_has_bounds_and_headers_of_its_own() {
    let (file, host) = lab("proxy");
    run(&host, "create site blog https://forge.test/me/blog main").unwrap();
    run(&host, "create database data").unwrap();
    assert!(run(&host, "proxy data 50 60").is_err());
    assert!(run(&host, "proxy blog none").is_err());
    run(&host, "proxy blog 50 60").unwrap();
    assert!(run(&host, "proxy blog 50 60").is_err());
    run(&host, "header blog X-Frame-Options DENY").unwrap();
    assert!(run(&host, "header blog X-Frame-Options DENY").is_err());
    run(&host, "header blog x-frame-options SAMEORIGIN").unwrap();
    let told = run(&host, "declared").unwrap();
    assert!(told.contains("\nproxy=blog 50 60"), "{told}");
    assert!(told.contains("\nheader=blog x-frame-options SAMEORIGIN"));
    assert!(!told.contains("DENY"));
    for number in 1..30 {
        run(&host, &format!("header blog X-{number} a")).unwrap();
    }
    assert!(run(&host, "header blog X-30 a").is_err());
    run(&host, "unheader blog X-Frame-Options").unwrap();
    assert!(run(&host, "unheader blog X-Frame-Options").is_err());
    run(&host, "proxy blog none").unwrap();
    let told = run(&host, "declared").unwrap();
    assert!(
        !told.contains("proxy=") && !told.contains("rame-"),
        "{told}"
    );
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn an_application_pushed_to_has_the_keys_it_was_given() {
    const ANA: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB";
    let (file, host) = lab("push");
    assert!(run(&host, "create site blog push main").is_err());
    let host = host.pushing();
    assert!(run(&host, "capabilities").unwrap().contains("push"));
    run(&host, "create site blog push main").unwrap();
    run(&host, "create site other https://forge.test/me/other main").unwrap();
    assert!(run(&host, &format!("key other ana {ANA}")).is_err());
    assert!(run(&host, "unkey blog ana").is_err());
    run(&host, &format!("key blog ana {ANA}")).unwrap();
    assert!(run(&host, &format!("key blog ana {ANA}")).is_err());
    let told = run(&host, "declared").unwrap();
    assert!(
        told.contains("\npush=blog main\nkey=blog ana ssh-ed25519"),
        "{told}"
    );
    assert!(!told.contains("push=other"));
    let written = fs::read_to_string(&file).unwrap();
    assert!(
        written.contains("\"repository\":\"push/blog\""),
        "{written}"
    );
    for number in 1..20 {
        run(&host, &format!("key blog k{number} {ANA}")).unwrap();
    }
    assert!(run(&host, &format!("key blog k20 {ANA}")).is_err());
    run(&host, "unkey blog ana").unwrap();
    assert!(!run(&host, "declared").unwrap().contains(" ana "));
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn a_node_application_sleeps_behind_a_port_of_its_own() {
    let (file, host) = lab("sleep");
    run(&host, "create site blog https://forge.test/me/blog main").unwrap();
    run(&host, "create node shop https://forge.test/me/shop main").unwrap();
    assert!(run(&host, "sleep blog 15").is_err());
    assert!(run(&host, "sleep shop off").is_err());
    run(&host, "sleep shop 15").unwrap();
    assert!(run(&host, "sleep shop 15").is_err());
    run(&host, "sleep shop 30").unwrap();
    assert!(run(&host, "declared").unwrap().contains("\nsleep=shop 30"));
    run(&host, "create site other https://forge.test/me/other main").unwrap();
    let text = fs::read_to_string(&file).unwrap();
    let apps = serde_json::from_str::<serde_json::Value>(&text).unwrap()["apps"].clone();
    let ports = [
        &apps["shop"]["port"],
        &apps["shop"]["sleep"]["port"],
        &apps["other"]["port"],
    ];
    assert!(ports[0] != ports[1] && ports[1] != ports[2], "{text}");
    run(&host, "sleep shop off").unwrap();
    assert!(!run(&host, "declared").unwrap().contains("sleep="));
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn a_database_is_made_by_mariadb_when_asked() {
    let (file, host) = lab("mariadb");
    run(&host, "create database ledger mariadb").unwrap();
    run(&host, "create database books").unwrap();
    run(&host, "create node shop https://forge.test/me/shop main").unwrap();
    run(&host, "attach shop ledger").unwrap();
    let told = run(&host, "declared").unwrap();
    assert!(told.contains("ledger database mariadb\n") && told.contains("books database\n"));
    assert!(told.contains("attached=shop ledger"), "{told}");
    assert!(run(&host, "remove ledger").is_err());
    for refused in [
        "create database ledger mariadb",
        "create database other mysql",
        "create database mysql mariadb",
        "create database performance-schema mariadb",
        "create database other mariadb now",
    ] {
        let parsed = refused.parse::<Action>();
        assert!(
            parsed.is_err() || host.execute(&parsed.unwrap()).is_err(),
            "{refused}"
        );
    }
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn a_database_created_apart_is_given_to_applications_and_taken_back() {
    let (file, host) = lab("attach");
    run(&host, "create database ledger").unwrap();
    run(&host, "create node shop https://forge.test/me/shop main").unwrap();
    run(&host, "create node till https://forge.test/me/till main").unwrap();
    run(
        &host,
        "create node full https://forge.test/me/full main database",
    )
    .unwrap();
    assert!(run(&host, "attach shop nothing").is_err());
    assert!(run(&host, "attach shop till").is_err());
    assert!(run(&host, "attach ledger ledger").is_err());
    assert!(run(&host, "attach full ledger").is_err());
    assert!(run(&host, "detach shop").is_err());
    run(&host, "attach shop ledger").unwrap();
    run(&host, "attach till ledger").unwrap();
    assert!(run(&host, "attach shop ledger").is_err());
    assert!(run(&host, "declared")
        .unwrap()
        .contains("\nattached=shop ledger"));
    assert!(run(&host, "remove ledger").is_err());
    run(&host, "detach shop").unwrap();
    assert!(run(&host, "remove ledger").is_err());
    run(&host, "remove till").unwrap();
    run(&host, "remove ledger").unwrap();
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn a_secret_address_is_kept_as_a_digest_under_a_name_of_its_own() {
    let (file, host) = lab("hook");
    let digest = "b4d87524393b45e7793e23f192e6a85a10bae6fb2679e996a7acb8ca60b4c88d";
    run(&host, "create database ledger").unwrap();
    run(&host, "create site blog https://forge.test/me/blog main").unwrap();
    assert!(run(&host, &format!("hook ledger cms {digest}")).is_err());
    assert!(run(&host, "unhook blog cms").is_err());
    run(&host, &format!("hook blog cms {digest}")).unwrap();
    assert!(run(&host, &format!("hook blog cms {digest}")).is_err());
    let told = run(&host, "declared").unwrap();
    assert!(
        told.contains("\nhook=blog cms") && !told.contains(digest),
        "{told}"
    );
    run(&host, "unhook blog cms").unwrap();
    assert!(!run(&host, "declared").unwrap().contains("hook="));
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn each_kind_of_application_takes_the_build_settings_that_mean_something_for_it() {
    let (file, host) = lab("recipe");
    run(&host, "create site blog https://forge.test/me/all main").unwrap();
    run(&host, "create node shop https://forge.test/me/all main").unwrap();
    run(
        &host,
        "create dockerfile api https://forge.test/me/all main 8080",
    )
    .unwrap();
    for wrong in [
        "recipe none folder=a",
        "recipe blog start=serve",
        "recipe shop result=dist",
        "recipe api script=build",
        "recipe blog usual",
    ] {
        assert!(run(&host, wrong).is_err(), "{wrong}");
    }
    run(&host, "recipe api folder=services/api").unwrap();
    run(&host, "recipe shop folder=apps/shop start=serve").unwrap();
    run(
        &host,
        "recipe blog folder=apps/blog result=.output/public node=22",
    )
    .unwrap();
    assert!(run(&host, "recipe api folder=services/api").is_err());
    let told = run(&host, "declared").unwrap();
    assert!(
        told.contains("\nrecipe=shop folder=apps/shop start=serve"),
        "{told}"
    );
    run(&host, "recipe shop usual").unwrap();
    assert!(!run(&host, "declared").unwrap().contains("recipe=shop"));
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn a_task_is_suspended_without_losing_its_times() {
    let (file, host) = lab("suspend");
    run(&host, "create node shop https://forge.test/me/all main").unwrap();
    assert!(run(&host, "suspend shop clean").is_err());
    run(&host, "schedule shop clean daily").unwrap();
    run(&host, "schedule shop import never").unwrap();
    assert!(run(&host, "suspend shop import").is_err());
    assert!(run(&host, "resume shop clean").is_err());
    run(&host, "suspend shop clean").unwrap();
    assert!(run(&host, "suspend shop clean").is_err());
    let told = run(&host, "declared").unwrap();
    assert!(told.contains("\nschedule=shop clean daily"), "{told}");
    assert!(told.contains("\nsuspended=shop clean"), "{told}");
    run(&host, "schedule shop clean weekly").unwrap();
    assert!(run(&host, "declared")
        .unwrap()
        .contains("\nsuspended=shop clean"));
    run(&host, "resume shop clean").unwrap();
    run(&host, "suspend shop clean").unwrap();
    run(&host, "unschedule shop clean").unwrap();
    assert!(!run(&host, "declared").unwrap().contains("suspended="));
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn a_task_that_runs_all_the_time_is_not_for_an_application_that_sleeps() {
    let (file, host) = lab("always");
    run(&host, "create node shop https://forge.test/me/all main").unwrap();
    run(&host, "schedule shop queue always").unwrap();
    let told = run(&host, "declared").unwrap();
    assert!(told.contains("\nschedule=shop queue always"), "{told}");
    assert!(run(&host, "sleep shop 15").is_err());
    run(&host, "suspend shop queue").unwrap();
    assert!(run(&host, "sleep shop 15").is_err());
    run(&host, "unschedule shop queue").unwrap();
    run(&host, "sleep shop 15").unwrap();
    assert!(run(&host, "schedule shop queue always").is_err());
    run(&host, "schedule shop queue daily").unwrap();
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn an_application_opens_to_some_groups_and_back_to_whoever_signs_in() {
    let (file, host) = lab("among");
    let host = host.joined(file.with_file_name("report"));
    run(&host, "use signin pocket-id").unwrap();
    run(&host, "create site blog https://github.com/me/blog main").unwrap();
    run(&host, "join blog for writers,editors").unwrap();
    let told = run(&host, "declared").unwrap();
    assert!(
        told.ends_with("\njoin=blog\namong=blog editors,writers"),
        "{told}"
    );
    assert!(run(&host, "join blog for editors,writers").is_err());
    run(&host, "join blog").unwrap();
    assert!(run(&host, "declared").unwrap().ends_with("\njoin=blog"));
    run(&host, "join blog for editors").unwrap();
    run(&host, "leave blog").unwrap();
    assert!(!run(&host, "declared").unwrap().contains("among="));
    run(&host, "join blog").unwrap();
    assert!(run(&host, "declared").unwrap().ends_with("\njoin=blog"));
}

#[test]
fn an_address_elsewhere_is_watched_and_shown() {
    let (_, executor) = lab("watch");
    for text in [
        "create watch partner https://partner.example.org/health",
        "create watch mail tcp://mail.example.org:25",
        "create watch router http://192.0.2.1:8080/",
    ] {
        assert_eq!(text.parse::<Action>().unwrap().to_string(), text);
        run(&executor, text).unwrap();
    }
    run(&executor, "create status open").unwrap();
    run(&executor, "announce open partner").unwrap();
    let told = run(&executor, "declared").unwrap();
    for line in [
        "partner watch",
        "watch=partner https://partner.example.org/health",
        "shown=open partner",
    ] {
        assert!(told.lines().any(|one| one == line), "{told}");
    }
    assert!(run(&executor, "limit partner 5").is_err());
    run(&executor, "remove partner").unwrap();
    assert!(!run(&executor, "declared").unwrap().contains("partner"));
}

#[test]
fn what_is_watched_is_a_plain_address() {
    for address in [
        "ftp://example.org",
        "https://",
        "https://me:secret@example.org/",
        "https://example.org/?token=1",
        "https://example.org:0/",
        "https://example.org:70000/",
        "tcp://example.org",
        "tcp://example.org:25/x",
        "file:///etc/passwd",
        "https://example.org/../x",
        "https://localhost/",
    ] {
        let text = format!("create watch one {address}");
        assert!(text.parse::<Action>().is_err(), "{text}");
    }
}

#[test]
fn a_portal_takes_a_sign_in_and_shows_links() {
    let (_, executor) = lab("portal");
    run(&executor, "create link wiki https://wiki.example.org/a").unwrap();
    run(
        &executor,
        "create link books https://books.example.org for editors,writers",
    )
    .unwrap();
    let told = run(&executor, "declared").unwrap();
    for line in [
        "wiki link",
        "link=wiki https://wiki.example.org/a",
        "among=books editors,writers",
    ] {
        assert!(told.lines().any(|one| one == line), "{told}");
    }
    for text in [
        "create link one tcp://mail.example.org:25",
        "create link one https://example.org for",
        "create link one https://example.org for A",
        "create link one javascript:alert(1)",
    ] {
        assert!(text.parse::<Action>().is_err(), "{text}");
    }
    let text = "create link books https://books.example.org for editors,writers";
    assert_eq!(text.parse::<Action>().unwrap().to_string(), text);
}

#[test]
fn an_image_built_here_has_tasks_too_and_a_compose_file_has_none() {
    let (file, host) = lab("image-tasks");
    run(
        &host,
        "create dockerfile shop https://github.com/me/shop main 80",
    )
    .unwrap();
    run(
        &host,
        "create compose stack https://github.com/me/stack main web 80",
    )
    .unwrap();
    run(&host, "schedule shop clean never").unwrap();
    run(&host, "before shop migrate").unwrap();
    let told = run(&host, "declared").unwrap();
    assert!(told.contains("\nschedule=shop clean never"), "{told}");
    assert!(told.contains("\nbefore=shop migrate"), "{told}");
    // The name of a task, never a command.
    assert!("schedule shop /bin/sh daily".parse::<Action>().is_err());
    assert!("before shop rm -rf".parse::<Action>().is_err());
    assert!(run(&host, "schedule stack clean daily").is_err());
    assert!(run(&host, "before stack migrate").is_err());
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn what_is_built_here_bears_labels_to_be_published_with_others() {
    let (file, host) = lab("labels");
    run(&host, "create node shop https://github.com/me/shop main").unwrap();
    run(&host, "create image wiki docker.io/me/wiki:1 80").unwrap();
    run(&host, "label shop night,front").unwrap();
    assert!(run(&host, "label shop front,night").is_err());
    assert!(run(&host, "declared")
        .unwrap()
        .contains("\nlabels=shop front,night"));
    assert!(run(&host, "label wiki front").is_err());
    assert!(run(&host, "label absent front").is_err());
    for wrong in [
        "label shop Front",
        "label shop a,a",
        "label shop",
        "label shop a b",
    ] {
        assert!(wrong.parse::<Action>().is_err(), "{wrong}");
    }
    assert_eq!(
        "label shop front,night"
            .parse::<Action>()
            .unwrap()
            .to_string(),
        "label shop front,night"
    );
    run(&host, "label shop none").unwrap();
    assert!(!run(&host, "declared").unwrap().contains("labels="));
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn a_task_from_elsewhere_is_waited_for_by_the_digest_of_its_address() {
    let (file, host) = lab("signals");
    let digest = "a".repeat(64);
    run(&host, &format!("create signal night-copy 24h {digest}")).unwrap();
    assert!(run(&host, &format!("create signal night-copy 1h {digest}")).is_err());
    let told = run(&host, "declared").unwrap();
    assert!(told.contains("night-copy signal"), "{told}");
    assert!(told.contains("\nsignal=night-copy 24h") && !told.contains(&digest));
    for wrong in [
        "4m", "0h", "721h", "91d", "24", "h", "1w", "24H", "+5h", "05h", "",
    ] {
        let asked = format!("create signal other {wrong} {digest}");
        assert!(asked.parse::<Action>().is_err(), "{wrong}");
    }
    assert!("create signal other 24h secret".parse::<Action>().is_err());
    run(&host, "remove night-copy").unwrap();
    assert!(!run(&host, "declared").unwrap().contains("night-copy"));
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn a_usual_alert_of_the_host_is_turned_off_and_back_on() {
    let (file, host) = lab("usual");
    assert!(run(&host, "warn memory on").is_err());
    run(&host, "warn memory off").unwrap();
    run(&host, "warn load off").unwrap();
    assert!(run(&host, "warn load off").is_err());
    let told = run(&host, "declared").unwrap();
    assert!(told.contains("quiet=load,memory"), "{told}");
    assert!(!told.contains("alerts alerts"), "{told}");
    run(&host, "warn memory on").unwrap();
    run(&host, "warn load on").unwrap();
    assert!(!run(&host, "declared").unwrap().contains("quiet="));
    for wrong in [
        "warn",
        "warn memory",
        "warn cpu off",
        "warn memory maybe",
        "warn load off now",
    ] {
        assert!(wrong.parse::<Action>().is_err(), "{wrong}");
    }
    run(&host, "create database alerts").unwrap();
    assert!(run(&host, "warn load off").is_err());
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn a_container_reads_the_files_of_another_one_which_cannot_go_meanwhile() {
    let (file, host) = lab("mounted");
    run(&host, "create image photos ghcr.io/me/photos:1 80 /data").unwrap();
    run(&host, "create image gallery ghcr.io/me/gallery:1 80 /data").unwrap();
    run(&host, "create image bare ghcr.io/me/bare:1 80").unwrap();
    run(&host, "create database notes").unwrap();
    for refused in [
        "mount gallery bare /photos",
        "mount gallery notes /photos",
        "mount gallery absent /photos",
        "mount notes photos /photos",
        "mount gallery photos /data",
        "mount gallery photos /data/photos",
        "unmount gallery photos",
    ] {
        assert!(run(&host, refused).is_err(), "{refused}");
    }
    run(&host, "mount gallery photos /photos").unwrap();
    assert!(run(&host, "mount gallery photos /photos").is_err());
    run(&host, "mount gallery photos /srv/photos").unwrap();
    run(&host, "mount bare photos /data").unwrap();
    assert!(run(&host, "mount bare gallery /data/more").is_err());
    run(&host, "mount bare gallery /data-too").unwrap();
    let told = run(&host, "declared").unwrap();
    assert!(
        told.contains("mounted=gallery photos /srv/photos"),
        "{told}"
    );
    assert!(run(&host, "remove photos").is_err());
    run(&host, "unmount bare photos").unwrap();
    run(&host, "remove gallery").unwrap_err();
    run(&host, "remove bare").unwrap();
    run(&host, "remove gallery").unwrap();
    run(&host, "remove photos").unwrap();
    for wrong in [
        "mount gallery photos",
        "mount gallery photos /",
        "mount gallery photos photos",
        "mount gallery photos /a/../b",
        "mount gallery photos /a:rw",
        "mount gallery gallery /photos",
        "mount gallery photos /photos rw",
    ] {
        assert!(wrong.parse::<Action>().is_err(), "{wrong}");
    }
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn a_service_of_the_host_is_looked_at_and_never_acted_on() {
    let (file, host) = lab("units");
    let directory = file.parent().unwrap().to_path_buf();
    let asked = directory.join("systemctl");
    fs::write(
        &asked,
        "#!/bin/sh\necho \"$@\" >> \"$0.log\"\ncase \"$2\" in gone*) echo LoadState=not-found; echo ActiveState=inactive ;; *) echo LoadState=loaded; echo ActiveState=active; echo StateChangeTimestamp=@1700000000 ;; esac\n",
    )
    .unwrap();
    fs::set_permissions(&asked, fs::Permissions::from_mode(0o755)).unwrap();
    let host = host.system(asked.clone(), "/proc/net".into());
    assert_eq!(run(&host, "units").unwrap(), "");
    run(&host, "create unit mail postfix").unwrap();
    run(&host, "create unit old gone@1").unwrap();
    assert!(run(&host, "create unit mail dovecot").is_err());
    assert_eq!(
        run(&host, "units").unwrap(),
        "mail postfix active 1700000000\nold gone@1 absent -"
    );
    for refused in [
        "restart postfix",
        "stop mail",
        "logs postfix",
        "inspect postfix",
    ] {
        let action = refused.parse::<Action>();
        assert!(
            action.is_err() || host.execute(&action.unwrap()).is_err(),
            "{refused}"
        );
    }
    let kept = fs::read_to_string(directory.join("systemctl.log")).unwrap();
    assert!(kept.lines().all(|line| line.starts_with("show ")), "{kept}");
    for wrong in [
        "",
        "-a",
        "a b",
        "a;b",
        "a/b",
        "postfix.service",
        "$(id)",
        "a\\x2d",
    ] {
        assert!(
            format!("create unit one {wrong}")
                .parse::<Action>()
                .is_err(),
            "{wrong}"
        );
    }
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_certificate_is_asked_only_where_the_host_knows_its_authority() {
    let (file, without) = lab("vouched");
    run(&without, "create image wiki ghcr.io/me/wiki:1 80").unwrap();
    assert!(run(&without, "vouch wiki on").is_err());
    assert!(!run(&without, "capabilities").unwrap().contains("vouch"));
    let host = Executor::new([])
        .unwrap()
        .declaring(file.clone())
        .vouching();
    assert!(run(&host, "capabilities").unwrap().contains(",vouch"));
    assert!(run(&host, "vouch wiki off").is_err());
    run(&host, "vouch wiki on").unwrap();
    assert!(run(&host, "vouch wiki on").is_err());
    run(&host, "route wiki wiki.example.org private").unwrap();
    assert!(run(&host, "declared").unwrap().contains("vouched=wiki"));
    run(&without, "vouch wiki off").unwrap();
    assert!(!run(&host, "declared").unwrap().contains("vouched"));
    run(&host, "create database notes").unwrap();
    assert!(run(&host, "vouch notes on").is_err());
    for wrong in [
        "vouch wiki",
        "vouch wiki yes",
        "vouch ../x on",
        "vouch wiki on now",
    ] {
        assert!(wrong.parse::<Action>().is_err(), "{wrong}");
    }
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn the_answers_of_some_paths_are_kept_for_a_time() {
    let (file, host) = lab("cached");
    run(&host, "create image wiki ghcr.io/me/wiki:1 80").unwrap();
    assert!(run(&host, "purge wiki").is_err());
    run(&host, "cache wiki /assets/* 3600").unwrap();
    assert!(run(&host, "cache wiki /assets/* 3600").is_err());
    run(&host, "cache wiki /assets/* 60").unwrap();
    run(&host, "cache wiki /logo.svg 5").unwrap();
    let told = run(&host, "declared").unwrap();
    assert!(told.contains("cached=wiki /assets/* 60") && told.contains("cached=wiki /logo.svg 5"));
    run(&host, "purge wiki").unwrap();
    run(&host, "purge wiki").unwrap();
    assert!(fs::read_to_string(&file).unwrap().contains("\"purged\":2"));
    run(&host, "uncache wiki /logo.svg").unwrap();
    assert!(run(&host, "uncache wiki /logo.svg").is_err());
    for number in 1..20 {
        run(&host, &format!("cache wiki /{number} 5")).unwrap();
    }
    assert!(run(&host, "cache wiki /more 5").is_err());
    run(&host, "create database notes").unwrap();
    assert!(run(&host, "cache notes /a 5").is_err());
    for wrong in [
        "cache wiki /* 5",
        "cache wiki / 5",
        "cache wiki /a 0",
        "cache wiki /a 05",
        "cache wiki /a 2592001",
        "cache wiki /../a 5",
        "cache wiki /oauth2/* 5",
        "cache wiki /a;b 5",
        "cache wiki /a",
        "purge wiki now",
    ] {
        assert!(wrong.parse::<Action>().is_err(), "{wrong}");
    }
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn a_container_is_given_only_the_shares_of_its_host() {
    let (file, without) = lab("connected");
    run(&without, "create image wiki ghcr.io/me/wiki:1 80 /data").unwrap();
    run(&without, "create image photos ghcr.io/me/photos:1 80 /data").unwrap();
    assert!(run(&without, "connect wiki nas /library").is_err());
    assert!(!run(&without, "capabilities").unwrap().contains("shares="));
    let host = Executor::new([]).unwrap().declaring(file.clone());
    let host = host.sharing(vec!["nas".into(), "films".into()]);
    let can = run(&host, "capabilities").unwrap();
    assert!(can.contains(",connect") && can.contains("shares=nas,films"));
    assert!(run(&host, "connect wiki other /library").is_err());
    assert!(run(&host, "connect wiki nas /data/library").is_err());
    run(&host, "connect wiki nas /library").unwrap();
    assert!(run(&host, "connect wiki nas /library").is_err());
    assert!(run(&host, "connect wiki films /library/films").is_err());
    assert!(run(&host, "mount wiki photos /library").is_err());
    run(&host, "mount wiki photos /photos").unwrap();
    assert!(run(&host, "connect wiki films /photos").is_err());
    let told = run(&host, "declared").unwrap();
    assert!(told.contains("connected=wiki nas /library"));
    let change: Action = "connect wiki nas /library".parse().unwrap();
    assert!(matches!(change, Action::Declare(change) if change.lender() == Some("nas")));
    run(&without, "disconnect wiki nas").unwrap();
    assert!(run(&without, "disconnect wiki nas").is_err());
    run(&host, "create database notes").unwrap();
    assert!(run(&host, "connect notes nas /library").is_err());
    for wrong in [
        "connect wiki nas",
        "connect wiki nas library",
        "connect wiki nas /a/../b",
        "connect wiki ../nas /a",
        "disconnect wiki",
    ] {
        assert!(wrong.parse::<Action>().is_err(), "{wrong}");
    }
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn the_measures_an_application_publishes_are_collected() {
    let (file, host) = lab("scraped");
    run(&host, "create image wiki ghcr.io/me/wiki:1 80").unwrap();
    assert!(run(&host, "unscrape wiki").is_err());
    run(&host, "scrape wiki /metrics").unwrap();
    assert!(run(&host, "scrape wiki /metrics").is_err());
    assert!(run(&host, "declared")
        .unwrap()
        .contains("scraped=wiki /metrics"));
    run(&host, "unscrape wiki").unwrap();
    assert!(!run(&host, "declared").unwrap().contains("scraped="));
    run(&host, "create node shop https://forge.example/me/shop main").unwrap();
    run(&host, "sleep shop 15").unwrap();
    assert!(run(&host, "scrape shop /metrics").is_err());
    run(&host, "sleep shop off").unwrap();
    run(&host, "scrape shop /metrics").unwrap();
    assert!(run(&host, "sleep shop 15").is_err());
    run(&host, "create site blog https://forge.example/me/blog main").unwrap();
    assert!(run(&host, "scrape blog /metrics").is_err());
    for wrong in [
        "scrape wiki",
        "scrape wiki /",
        "scrape wiki metrics",
        "scrape wiki /a;b",
        "scrape wiki /a /b",
    ] {
        assert!(wrong.parse::<Action>().is_err(), "{wrong}");
    }
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn an_alert_looks_at_the_measures_of_an_application() {
    let (file, host) = lab("ruled");
    run(&host, "create image wiki ghcr.io/me/wiki:1 80").unwrap();
    let failing = "share asked_total{code=5*} of asked_total 5m above 2.5";
    assert!(run(&host, &format!("rule wiki failing {failing}")).is_err());
    run(&host, "scrape wiki /metrics").unwrap();
    run(&host, &format!("rule wiki failing {failing}")).unwrap();
    assert!(run(&host, &format!("rule wiki failing {failing}")).is_err());
    assert!(run(&host, "unrule wiki other").is_err());
    let told = run(&host, "declared").unwrap();
    assert!(
        told.contains(&format!("rule=wiki failing {failing}")),
        "{told}"
    );
    assert!(run(&host, "unscrape wiki").is_err());
    for n in 1..10 {
        run(&host, &format!("rule wiki r{n} rate a 5m above {n}")).unwrap();
    }
    assert!(run(&host, "rule wiki more rate a 5m above 1").is_err());
    run(&host, "rule wiki failing rate a 5m above 1").unwrap();
    for label in [
        "failing", "r1", "r2", "r3", "r4", "r5", "r6", "r7", "r8", "r9",
    ] {
        run(&host, &format!("unrule wiki {label}")).unwrap();
    }
    run(&host, "unscrape wiki").unwrap();
    for wrong in [
        "rule wiki a rate b",
        "foresee wiki rate b",
        "rule wiki A rate b 5m above 1",
    ] {
        assert!(wrong.parse::<Action>().is_err(), "{wrong}");
    }
    let asked = format!("foresee wiki {failing}");
    assert_eq!(asked.parse::<Action>().unwrap().to_string(), asked);
    assert!(run(&host, &asked).is_err(), "nothing keeps measures here");
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn a_tile_shows_figures_its_application_tells() {
    let (file, host) = lab("figures");
    let host = host.joined(file.with_file_name("report"));
    run(&host, "use signin pocket-id").unwrap();
    run(&host, "create node shop https://forge.example/me/shop main").unwrap();
    let sold = "indicate shop sold /api/stats data.0.sold X-Key STATS_KEY";
    assert!(run(&host, sold).is_err(), "it has no tile");
    run(&host, "join shop").unwrap();
    run(&host, sold).unwrap();
    assert!(run(&host, sold).is_err());
    assert!(run(&host, "sleep shop 15").is_err());
    let told = run(&host, "declared").unwrap();
    assert!(
        told.contains("indicator=shop sold /api/stats data.0.sold X-Key STATS_KEY"),
        "{told}"
    );
    for n in 1..4 {
        run(&host, &format!("indicate shop n{n} /api/stats n{n}")).unwrap();
    }
    assert!(run(&host, "indicate shop more /api/stats n").is_err());
    assert!(run(&host, "unindicate shop other").is_err());
    for label in ["sold", "n1", "n2", "n3"] {
        run(&host, &format!("unindicate shop {label}")).unwrap();
    }
    assert!(!run(&host, "declared").unwrap().contains("indicator="));
    run(&host, "sleep shop 15").unwrap();
    assert!(run(&host, "indicate shop sold /api/stats n").is_err());
    for wrong in [
        "indicate shop sold stats n",
        "indicate shop sold /stats a..b",
        "indicate shop sold /stats a X-Key",
        "indicate shop sold /stats a Host KEY",
        "indicate shop sold /stats a X-Key K-E",
        "indicate shop sold /stats a|b",
        "indicate shop Sold /stats a",
    ] {
        assert!(wrong.parse::<Action>().is_err(), "{wrong}");
    }
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn a_device_comes_in_by_its_own_key_and_an_address_of_its_own() {
    let (file, none) = lab("device");
    let key = |first: char| format!("{first}{}8=", "a".repeat(41));
    let create = |name: &str, first| format!("create device {name} {}", key(first));
    assert!(run(&none, &create("phone", 'a')).is_err(), "no network");
    let host = Executor::new([]).unwrap().declaring(file.clone());
    let host = host.with_network(file.with_file_name("network"));
    run(&host, "use network wireguard").unwrap();
    run(&host, &create("phone", 'a')).unwrap();
    run(&host, &create("laptop", 'b')).unwrap();
    assert!(run(&host, &create("other", 'b')).is_err(), "the same key");
    assert!(run(&host, "remove network").is_err());
    let numbers = || {
        let kept: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        ["phone", "laptop", "other"].map(|name| kept["apps"][name]["number"].as_u64())
    };
    assert_eq!(numbers(), [Some(2), Some(3), None]);
    run(&host, "remove phone").unwrap();
    run(&host, &create("other", 'c')).unwrap();
    assert_eq!(numbers(), [None, Some(3), Some(2)]);
    let told = run(&host, "declared").unwrap();
    assert!(
        told.contains("numbered=laptop 3") && !told.contains(&key('b')),
        "{told}"
    );
    for wrong in [
        "",
        "short",
        &"a".repeat(44),
        &format!("{}9=", "a".repeat(42)),
    ] {
        let text = format!("create device phone {wrong}");
        assert!(text.parse::<Action>().is_err(), "{wrong}");
    }
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn one_public_application_answers_the_domains_of_its_customers() {
    let (file, none) = lab("welcome");
    let shop = "create node shop https://forge.example.org/me/shop main";
    run(&none, shop).unwrap();
    assert!(run(&none, "welcome shop /known").is_err(), "no authority");
    let host = Executor::new([]).unwrap().declaring(file.clone());
    let host = host.publishing().welcoming();
    assert!(run(&host, "welcome shop /known").is_err(), "not public");
    run(&host, "route shop shop.example.org public").unwrap();
    run(&host, "welcome shop /known").unwrap();
    assert!(run(&host, "welcome shop /known").is_err(), "already so");
    assert!(run(&host, "declared")
        .unwrap()
        .contains("admitted=shop /known"));
    for conflict in ["route shop shop.example.org private", "sleep shop 15"] {
        assert!(run(&host, conflict).is_err(), "{conflict}");
    }
    run(&host, &shop.replace("shop", "other")).unwrap();
    run(&host, "route other other.example.org public").unwrap();
    assert!(
        run(&host, "welcome other /known").is_err(),
        "another has them"
    );
    run(&host, "unwelcome shop").unwrap();
    run(&host, "welcome other /known").unwrap();
    for wrong in [
        "welcome shop",
        "welcome shop /",
        "welcome shop known",
        "welcome shop /a?b",
    ] {
        assert!(wrong.parse::<Action>().is_err(), "{wrong}");
    }
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn a_hidden_host_calls_a_gateway_that_serves_its_addresses() {
    let (file, _) = lab("relay");
    let host = Executor::new([]).unwrap().declaring(file.clone());
    let host = host.with_network(file.with_file_name("network"));
    let key = format!("{}8=", "a".repeat(42));
    run(&host, "use network wireguard").unwrap();
    run(&host, &format!("create device home {key}")).unwrap();
    let relay = "create relay shop shop.example.org home https";
    assert!(run(&host, relay).is_err(), "nothing public here");
    let host = host.publishing();
    assert!(run(&host, "create relay shop shop.example.org none https").is_err());
    run(&host, relay).unwrap();
    assert!(run(&host, "create relay two shop.example.org home http").is_err());
    assert!(
        run(&host, "remove home").is_err(),
        "an address is served by it"
    );
    let told = run(&host, "declared").unwrap();
    assert!(
        told.contains("relayed=shop shop.example.org home https"),
        "{told}"
    );
    run(&host, "remove shop").unwrap();
    run(&host, "remove home").unwrap();
    let uplink = format!("create uplink gateway gateway.example.org:51820 {key} 10.90.7.2");
    run(&host, &uplink).unwrap();
    assert!(run(&host, &uplink.replace("uplink gateway", "uplink other")).is_err());
    for wrong in [
        uplink.replace("10.90.7.2", "203.0.113.2"),
        uplink.replace(":51820", ""),
        uplink.replace("8=", "9="),
        relay.replace("https", "tcp"),
        relay.replace("shop.example.org", "shop"),
    ] {
        assert!(wrong.parse::<Action>().is_err(), "{wrong}");
    }
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn changes_made_together_are_all_written_or_none_is() {
    let (_, executor) = lab("together");
    let source = "https://forge.example/me/shop main";
    let asked =
        format!("together shop + create node shop {source} database + schedule shop clean daily");
    assert!(run(&executor, &asked).unwrap().contains("recorded"));
    let declared = run(&executor, "declared").unwrap();
    assert!(declared.contains("shop node") && declared.contains("clean"));
    let taken = format!(
        "together wiki + create node wiki {source} + attach wiki shop + create database shop"
    );
    assert!(run(&executor, &taken).is_err());
    assert_eq!(run(&executor, "declared").unwrap(), declared);
}

#[test]
fn what_is_protected_is_neither_removed_nor_written_over() {
    const REFUSAL: &str = "this is protected: lift the protection first";
    let (file, _) = lab("protect");
    let nowhere = file.with_file_name("nowhere");
    let host = Executor::new([])
        .unwrap()
        .declaring(file)
        .saved(nowhere.clone())
        .lending(nowhere);
    run(&host, "create database shop").unwrap();
    assert!(run(&host, "protect other").is_err());
    assert!(run(&host, "unprotect shop").is_err(), "already so");
    run(&host, "protect shop").unwrap();
    assert!(run(&host, "protect shop").is_err(), "already so");
    assert!(run(&host, "declared").unwrap().contains("protected=shop"));
    for refused in ["remove shop", "restore shop 1a2b3c4d", "load shop shop.sql"] {
        assert_eq!(run(&host, refused).unwrap_err(), REFUSAL, "{refused}");
    }
    assert_ne!(run(&host, "restore other 1a2b3c4d").unwrap_err(), REFUSAL);
    run(&host, "unprotect shop").unwrap();
    assert!(!run(&host, "declared").unwrap().contains("protected="));
    assert_ne!(run(&host, "load shop shop.sql").unwrap_err(), REFUSAL);
    run(&host, "remove shop").unwrap();
    for bad in [
        "protect",
        "protect shop now",
        "protect Shop",
        "unprotect ../shop",
    ] {
        assert!(bad.parse::<Action>().is_err(), "{bad}");
    }
}

#[test]
fn a_front_is_given_the_public_keys_of_a_backend_and_no_other() {
    let (_, host) = lab("borrow");
    for line in [
        "create compose base https://github.com/me/base main kong 8000",
        "create site front https://github.com/me/front main",
        "create node shop https://github.com/me/shop main",
        "create database data",
    ] {
        run(&host, line).unwrap();
    }
    let asked = "borrow front base address=VITE_URL,ANON_KEY=VITE_KEY";
    assert_eq!(asked.parse::<Action>().unwrap().to_string(), asked);
    run(&host, asked).unwrap();
    assert!(run(&host, asked).is_err(), "already so");
    let told = run(&host, "declared").unwrap();
    assert!(
        told.contains("borrowed=front base ANON_KEY=VITE_KEY,address=VITE_URL")
            || told.contains("borrowed=front base address=VITE_URL,ANON_KEY=VITE_KEY"),
        "{told}"
    );
    assert!(run(&host, "remove base").is_err(), "still given");
    assert!(
        run(&host, "borrow front base ANON_KEY=KEY").is_err(),
        "a site only shows"
    );
    assert!(run(&host, "borrow front data address=VITE_DATA").is_err());
    assert!(
        run(&host, "borrow front shop address=VITE_URL").is_err(),
        "given twice"
    );
    run(&host, "borrow shop base SERVICE_ROLE_KEY=BASE_KEY").unwrap();
    for bad in [
        "borrow front base",
        "borrow front front address=VITE_URL",
        "borrow front base SERVICE_ROLE_KEY=VITE_KEY",
        "borrow front base JWT_SECRET=NEXT_PUBLIC_KEY",
        "borrow front base ANON_KEY=VITE_KEY,address=VITE_KEY",
        "borrow front base ANON_KEY",
        "borrow front base ANON_KEY=VITE-KEY",
    ] {
        assert!(bad.parse::<Action>().is_err(), "{bad}");
    }
    run(&host, "unborrow front base").unwrap();
    assert!(run(&host, "unborrow front base").is_err());
    run(&host, "unborrow shop base").unwrap();
    run(&host, "remove base").unwrap();
}

#[test]
fn a_service_is_served_to_one_host_and_used_by_one_application() {
    const KEY: &str = "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=";
    const OTHER_KEY: &str = "TrMvSoP4jYQlY6RIzBgbssQqY3vxI2Pi+y71lOWWXX0=";
    let (_, host) = lab("mesh");
    for line in [
        "create node shop https://github.com/me/shop main",
        "create compose base https://github.com/me/base main kong 8000",
        "create site front https://github.com/me/front main",
        "create database data",
    ] {
        run(&host, line).unwrap();
    }
    let peer = format!("peer far {KEY} 10.91.0.2 far.example.org:51821");
    assert!(run(&host, &peer).is_err(), "no address of its own yet");
    assert!(run(&host, "part far").unwrap().contains("nothing to cut"));
    run(&host, "create mesh 10.91.0.1").unwrap();
    assert!(run(&host, "create mesh 10.91.0.9").is_err(), "only one");
    assert!(run(&host, "serve shop far").is_err(), "not linked yet");
    run(&host, &peer).unwrap();
    for taken in [
        format!("peer third {OTHER_KEY} 10.91.0.2 -"),
        format!("peer third {OTHER_KEY} 10.91.0.1 -"),
        format!("peer third {KEY} 10.91.0.3 -"),
    ] {
        assert!(run(&host, &taken).is_err(), "{taken}");
    }
    run(&host, &format!("peer third {OTHER_KEY} 10.91.0.3 -")).unwrap();

    run(&host, "serve shop far").unwrap();
    assert!(run(&host, "serve shop far").is_err(), "already so");
    assert!(run(&host, "unserve shop third").is_err(), "never lent");
    assert!(run(&host, "serve front far").is_err(), "only files");
    assert!(run(&host, "serve data far").is_err());
    run(&host, "reach base STOCK_URL stock far 28602").unwrap();
    assert!(run(&host, "reach base STOCK_URL stock nowhere 28602").is_err());
    assert!(run(&host, "reach front STOCK_URL stock far 28602").is_err());
    assert!(run(&host, "borrow base shop address=STOCK_URL").is_err());
    run(&host, "borrow base shop address=SHOP_URL").unwrap();
    assert!(run(&host, "reach base SHOP_URL stock far 28602").is_err());

    let told = run(&host, "declared").unwrap();
    for line in [
        "meshed=10.91.0.1",
        "peer=far 10.91.0.2",
        "served=shop 28600 far",
        "reached=base STOCK_URL stock far 28602",
    ] {
        assert!(told.lines().any(|one| one == line), "{line} in {told}");
    }
    assert!(run(&host, "remove mesh").is_err(), "still linked");
    run(&host, "part far").unwrap();
    let told = run(&host, "declared").unwrap();
    assert!(
        !told.contains("far") && told.contains("peer=third"),
        "{told}"
    );
    assert!(!told.contains("served=") && !told.contains("reached="));
    run(&host, "part third").unwrap();
    run(&host, "remove mesh").unwrap();
}

#[test]
fn a_host_that_declares_nothing_has_no_line_to_cut() {
    let host = Executor::new([]).unwrap();
    assert!(run(&host, "part far").unwrap().contains("nothing to cut"));
    assert!(run(&host, "create mesh 10.91.0.1").is_err());
    for bad in [
        "create mesh 10.90.0.1",
        "create mesh 10.91.0.255",
        "create mesh 10.91.0.0",
        "peer far short 10.91.0.2 -",
        "peer far xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg= 10.91.0.2 far;id:1",
        "reach base URL stock far 80",
        "reach base 9URL stock far 28600",
        "part",
        "part Far",
    ] {
        assert!(bad.parse::<Action>().is_err(), "{bad}");
    }
}

#[test]
fn a_path_of_an_address_is_answered_by_another_application() {
    let (file, host) = lab("paths");
    for name in ["shop", "api", "deep"] {
        run(
            &host,
            &format!("create image {name} ghcr.io/me/{name}:1 80"),
        )
        .unwrap();
    }
    run(
        &host,
        "create site blog https://github.com/me/blog.git main",
    )
    .unwrap();
    run(&host, "create database notes").unwrap();
    run(&host, "path shop /api api").unwrap();
    assert!(run(&host, "path shop /api api").is_err());
    run(&host, "path shop /api api strip").unwrap();
    run(&host, "path shop /api/v2 deep").unwrap();
    run(&host, "path blog /api api").unwrap();
    let told = run(&host, "declared").unwrap();
    assert!(told.contains("path=shop /api api strip\n"), "{told}");
    assert!(told.ends_with("path=shop /api/v2 deep"), "{told}");
    for refused in [
        "path shop /a absent",
        "path shop /a notes",
        "path shop /a blog",
        "path notes /a api",
        "path api /a deep",
        "path deep /a shop",
        "unpath shop /a",
        "remove api",
        "cache shop /api/* 60",
        "cache shop /api/v1/list 60",
    ] {
        assert!(run(&host, refused).is_err(), "{refused}");
    }
    run(&host, "cache shop /assets/* 60").unwrap();
    assert!(run(&host, "path shop /assets api").is_err());
    run(&host, "path shop /assets/live api").unwrap();
    for number in 0..17 {
        run(&host, &format!("path shop /{number} api")).unwrap();
    }
    assert!(run(&host, "path shop /more api").is_err());
    run(&host, "remove shop").unwrap();
    assert!(run(&host, "remove api").is_err());
    run(&host, "unpath blog /api").unwrap();
    run(&host, "remove api").unwrap();

    let change: Action = "path shop /api api strip public".parse().unwrap();
    assert_eq!(change.to_string(), "path shop /api api strip public");
    assert!(matches!(change, Action::Declare(change) if change.lender() == Some("api")));
    for wrong in [
        "path shop / api",
        "path shop /* api",
        "path shop /api/ api",
        "path shop /api/* api",
        "path shop api api",
        "path shop //api api",
        "path shop /a/../b api",
        "path shop /%61pi api",
        "path shop /a;b api",
        "path shop /(a|b) api",
        "path shop /a/b/c/d/e api",
        "path shop /_nidril api",
        "path shop /hooks/git api",
        "path shop /oauth2 api",
        "path shop /.well-known/acme-challenge api",
        "path shop /api shop",
        "path shop /api",
        "path shop /api api public strip",
        "path shop /api api whole",
        "unpath shop",
    ] {
        assert!(wrong.parse::<Action>().is_err(), "{wrong}");
    }
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn a_path_never_opens_more_than_the_application_behind_it() {
    let (file, host) = lab("guarded-paths");
    let host = host.publishing().vouching().joined(file.clone());
    run(&host, "create image shop ghcr.io/me/shop:1 80").unwrap();
    run(&host, "create image api ghcr.io/me/api:1 80").unwrap();
    run(&host, "path shop /api api").unwrap();
    assert!(run(&host, "route shop www.example.org public").is_err());
    run(&host, "path shop /api api public").unwrap();
    run(&host, "route shop www.example.org public").unwrap();
    assert!(run(&host, "path shop /api api").is_err());
    run(&host, "route api api.example.org public").unwrap();
    run(&host, "path shop /api api").unwrap();
    assert!(run(&host, "route api api.example.org private").is_err());

    assert!(run(&host, "join api").is_err());
    run(&host, "join shop").unwrap();
    run(&host, "join api").unwrap();
    assert!(run(&host, "leave shop").is_err());
    assert!(run(&host, "join api for editors,writers").is_err());
    run(&host, "join shop for editors").unwrap();
    run(&host, "join api for editors,writers").unwrap();
    assert!(run(&host, "join shop for editors,guests").is_err());
    assert!(run(&host, "vouch api on").is_err());
    run(&host, "vouch shop on").unwrap();
    run(&host, "vouch api on").unwrap();
    assert!(run(&host, "vouch shop off").is_err());
    run(&host, "unpath shop /api").unwrap();
    run(&host, "vouch shop off").unwrap();
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn a_private_repository_is_read_with_a_key_of_its_own_and_only_its_public_part_is_told() {
    const KEY: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB";
    const OTHER: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAICCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCC";
    let (file, host) = lab("reader");
    assert!(run(&host, "create site blog git@github.com:me/blog.git main").is_err());
    let readers = file.with_file_name("readers");
    fs::create_dir_all(readers.join("seen")).unwrap();
    let host = host.with_readers(readers.clone());
    let told = |host: &Executor| run(host, "declared").unwrap();
    assert!(run(&host, "capabilities").unwrap().contains(",reader"));

    run(&host, "create site blog git@github.com:me/blog.git main").unwrap();
    run(
        &host,
        "create site shop ssh://git@git.test:2222/me/shop main",
    )
    .unwrap();
    run(&host, "create site open https://github.com/me/open main").unwrap();
    let written = fs::read_to_string(&file).unwrap();
    assert!(written.contains("\"source\":\"ssh://git@github.com/me/blog.git\""));
    assert!(written.contains("\"repository\":\"me/blog\""));
    assert!(written.contains("\"repository\":\"me/shop\""));
    let first = told(&host);
    assert!(first.contains("\nreader=blog awaited\nforge=blog github.com known"));
    assert!(first.contains("\nreader=shop awaited\nforge=shop git.test:2222 unseen"));
    assert!(!first.contains("reader=open"));

    fs::write(readers.join("shop.pub"), format!("{KEY} nidril-shop\n")).unwrap();
    // Something else than a public key is never repeated.
    let private = "-----BEGIN OPENSSH PRIVATE KEY----- canary-private";
    fs::write(readers.join("blog.pub"), private).unwrap();
    fs::write(readers.join("seen/shop"), format!("other.test {OTHER}\n")).unwrap();
    let second = told(&host);
    assert!(second.contains(&format!("\nreader=shop {KEY}\n")));
    assert!(second.contains("forge=shop git.test:2222 unseen"));
    assert!(!second.contains("canary-private") && second.contains("reader=blog awaited"));
    fs::write(
        readers.join("seen/shop"),
        format!("git.test:2222 {OTHER}\n"),
    )
    .unwrap();
    assert!(told(&host).contains(&format!("forge=shop git.test:2222 seen {OTHER}")));

    assert!(run(&host, &format!("trust blog {OTHER}")).is_err());
    assert!(run(&host, &format!("trust open {OTHER}")).is_err());
    assert!(run(&host, "distrust shop").is_err());
    run(&host, &format!("trust shop {OTHER}")).unwrap();
    assert!(run(&host, &format!("trust shop {OTHER}")).is_err());
    assert!(told(&host).contains(&format!("forge=shop git.test:2222 trusted {OTHER}")));
    run(&host, "distrust shop").unwrap();

    assert!(run(&host, "reader open new").is_err());
    run(&host, "reader shop none").unwrap();
    assert!(run(&host, "reader shop none").is_err());
    assert!(told(&host).contains("\nreader=shop none\n"));
    run(&host, "reader shop new").unwrap();
    assert!(fs::read_to_string(&file).unwrap().contains("\"reader\":2"));
    assert!(!told(&host).contains("reader=shop none"));
    run(&host, "remove shop").unwrap();
    assert!(!told(&host).contains("reader=shop"));
    fs::remove_dir_all(file.parent().unwrap()).unwrap();
}
