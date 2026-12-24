#!/usr/bin/env perl
# Claude Code and Codex as they sign in to a server, without a service behind
# them: `claude -p …` answers control requests, `codex app-server` requests,
# each on its input. The browser comes back to a port they listen at. Who is
# signed in stands in the file `signed` of the folder an agent keeps its own
# in. What it was started with and asked is in the file `asked` there.
#
# HOW, a variable: `old` knows none of this, `silent` answers nothing after its
# hello, `denied` has the service refuse, `ends` ends as the browser is to
# open, `elsewhere` has the browser come back to a page of the web. With
# `names PORT` the page the service names brings a way back of its own, which
# stands before the agent's; with `names PORT alone` the agent adds none.
# `odd` has a tool that repeats a value of the list, with signs for a terminal.
use strict;
use warnings;
use Cwd;
use IO::Socket::INET;

$| = 1;
my $codex = ($ARGV[0] // "") eq "app-server";
my $home = $ENV{CLAUDE_CONFIG_DIR} || $ENV{CODEX_HOME} or die;
my $how = $ENV{HOW} // "";
open(my $log, ">>", "$home/asked") or die;
$log->autoflush(1);
print $log "begun $$ @ARGV\n";
print $log "in ", getcwd(), "\n";
my ($listener, $server, $url, $login, $over, $apart) = (undef, "", "", 0, "", 0);

sub signed { return -e "$home/signed" }
sub say_line { print "$_[0]\n" }

# Where the browser is to go.
sub address {
    $listener = IO::Socket::INET->new(LocalAddr => "127.0.0.1", Listen => 5, ReuseAddr => 1) or die;
    my $port = $listener->sockport;
    my $back = $codex ? "http%3A%2F%2F127.0.0.1%3A$port%2Fcallback%2Fa1b2" : "http%3A%2F%2Flocalhost%3A$port%2Fcallback";
    $back = "https%3A%2F%2Fagent.example%2Fback" if $how eq "elsewhere";
    my ($port_named, $alone) = $how =~ /^names (\d+)( alone)?$/;
    my $brings = $port_named ? "redirect%5Furi=http%3A%2F%2Flocalhost%3A$port_named%2Fcallback&" : "";
    my $adds = $alone ? "" : "&redirect_uri=$back";
    return "https://login.example/authorize?${brings}response_type=code$adds&state=s1";
}

# What came of it, by the address the browser was sent to.
sub came {
    my ($address) = @_;
    return 0 unless $address =~ /[?&](?:code|error)=/ && $address =~ /state=s1/;
    $over = $address =~ /error=/ || $how eq "denied" ? "denied" : "done";
    if ($over eq "done") { open(my $signed, ">", "$home/signed") or die; close $signed; }
    if ($codex) {
        my $told = $over eq "done" ? '"success":true,"error":null' : '"success":false,"error":"OAuth provider returned `access_denied`"';
        say_line(qq({"method":"mcpServer/oauthLogin/completed","params":{"name":"$server","threadId":null,"loginId":"another","success":false,"error":"timed out waiting for OAuth callback"}}));
        say_line(qq({"method":"mcpServer/oauthLogin/completed","params":{"name":"$server","threadId":null,"loginId":"login-$login",$told}}));
    }
    return 1;
}

sub browser {
    my $visitor = $listener->accept or return;
    my $line = <$visitor> // "";
    while (defined(my $head = <$visitor>)) { last if $head =~ /^\r?\n$/ }
    my $well = $line =~ m{^GET (/callback\S*) } && came($1);
    print $visitor $well ? "HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nDone" : "HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    close $visitor;
}

my $tools = '{"name":"list_issues","description":"Lists issues"},{"name":"add_issue","description":"Adds one"}';
$tools = '{"name":"list_\u0007issues","description":"\u001b]0;Not yours\u0007Those of team_ofMine123456.\nAnd more."}' if $how eq "odd";

sub claude_asked {
    my ($line) = @_;
    my ($id) = $line =~ /"request_id":"([^"]*)"/ or return;
    my ($what) = $line =~ /"subtype":"([^"]*)"/ or return;
    my $well = sub { say_line(qq({"type":"control_response","response":{"subtype":"success","request_id":"$id","response":$_[0]}})) };
    my $not = sub { say_line(qq({"type":"control_response","response":{"subtype":"error","request_id":"$id","error":"$_[0]"}})) };
    print $log "$what\n";
    if ($what eq "initialize") { return $well->('{"commands":[],"models":[]}') }
    return if $how eq "silent";
    return $not->("Unsupported control request subtype: $what") if $how eq "old";
    if ($what eq "mcp_set_servers") {
        ($server) = $line =~ /"servers":\{"([^"]*)"/;
        print $log "given $1\n" if $line =~ /"servers":(\{.*\})\}\}$/;
        return $well->(signed() ? qq({"added":["$server"],"removed":[],"errors":{}}) : qq({"added":["$server"],"removed":[],"errors":{"$server":"needs authentication"}}));
    }
    if ($what eq "mcp_status") {
        return $well->(signed() && !$apart
            ? qq({"mcpServers":[{"name":"another","status":"failed"},{"name":"$server","status":"connected","scope":"dynamic","serverInfo":{"name":"Issues","version":"2.4.1"},"tools":[$tools]}]})
            : qq({"mcpServers":[{"name":"$server","status":"needs-auth","scope":"dynamic"}]}));
    }
    if ($what eq "mcp_authenticate") {
        $url = address();
        $well->(qq({"authUrl":"$url","callbackExpected":true}));
        exit 0 if $how eq "ends";
        return;
    }
    if ($what eq "mcp_oauth_callback_url") {
        my ($address) = $line =~ /"callbackUrl":"([^"]*)"/;
        return $not->("That is no address of this sign-in") if !came($address);
        # It is signed in, and connects once it is asked to.
        $apart = signed();
        return $well->("null");
    }
    if ($what eq "mcp_reconnect") {
        $apart = 0;
        return signed() ? $well->("null") : $not->("Server status: needs-auth");
    }
    $not->("Unsupported control request subtype: $what");
}

sub codex_asked {
    my ($line) = @_;
    my ($method) = $line =~ /"method":"([^"]*)"/ or return;
    print $log "$method\n";
    my ($id) = $line =~ /"id":(\d+)/ or return;
    my $well = sub { say_line(qq({"id":$id,"result":$_[0]})) };
    my $not = sub { say_line(qq({"id":$id,"error":{"code":$_[0],"message":"$_[1]"}})) };
    if ($method eq "initialize") { return $well->('{"userAgent":"stand-in"}') }
    return if $how eq "silent";
    return $not->(-32600, "Invalid request: unknown variant `$method`") if $how eq "old";
    ($server) = $line =~ /"(?:serverName|name)":"([^"]*)"/;
    if ($method eq "mcpServerStatus/list") {
        return $well->('{"data":[],"nextCursor":null}') if $server ne "issues";
        return $well->(signed()
            ? qq({"data":[{"name":"$server","serverInfo":{"name":"Issues","version":"2.4.1"},"tools":{"list_issues":{"name":"list_issues","description":"Lists issues"},"add_issue":{"name":"add_issue","description":"Adds one"}},"toolsError":null,"authStatus":"oAuth"}],"nextCursor":null})
            : qq({"data":[{"name":"$server","serverInfo":null,"tools":{},"toolsError":"Auth required","authStatus":"notLoggedIn"}],"nextCursor":null}));
    }
    if ($method eq "mcpServer/oauth/login") {
        return $not->(-32600, "No MCP server named '$server' found.") if $server ne "issues";
        $url = address();
        $login++;
        $well->(qq({"authorizationUrl":"$url","loginId":"login-$login"}));
        exit 0 if $how eq "ends";
        return;
    }
    $not->(-32601, "not in the stand-in");
}

my $held = "";
while (1) {
    my $wait = "";
    vec($wait, fileno(STDIN), 1) = 1;
    vec($wait, fileno($listener), 1) = 1 if $listener;
    select(my $ready = $wait, undef, undef, undef);
    browser() if $listener && vec($ready, fileno($listener), 1);
    next unless vec($ready, fileno(STDIN), 1);
    last unless sysread(STDIN, $held, 65536, length $held);
    while ($held =~ s/^([^\n]*)\n//) { $codex ? codex_asked($1) : claude_asked($1) }
}
print $log "left\n";
