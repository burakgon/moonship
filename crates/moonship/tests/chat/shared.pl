#!/usr/bin/perl
# A stand-in for the `codex` a person runs in a Terminal and for the server in the background it shares, in
# one program: for whoever joins, JSON-RPC over a WebSocket on the Unix socket under CODEX_HOME, as Codex
# 0.178 answered in the lab; in the Terminal its own keys, words and reports. What a message begins with says
# what it does; lines that begin with a slash drive the stand-in itself. `app-server daemon start` starts the
# server alone in the background, as a chat of its own does, `app-server daemon restart` in place of the one that
# runs, once its turns have ended (codex-forces: the seconds after which it is ended with one, a minute as Codex
# 0.179; codex-turns: a conversation's id and words, said there just before; codex-tells-late: the seconds until it
# tells the server to end); files in HOME make it a Codex nobody signed in
# to (codex-signed-out), one older than the daemon (codex-old), one whose server does not come (codex-down), or
# one whose server comes late (codex-slow), or one that answers a change of settings late (codex-settings-late),
# or one that takes no settings for one conversation (codex-no-config), or one whose program shows and tells nothing in
# its Terminal while the file is there (codex-waits); codex-policy is its person's own rule for
# the environment of its commands, as JSON.
# With codex-draws in HOME its Terminal is Codex 0.179's own as the lab saw it: a prompt with its hint, a row while
# an answer runs, and /resume ID and /clear, which take it a moment (codex-swap: the seconds) in which what is typed
# is lost, or, with codex-hears, read afterwards, as a Codex on a busy computer reads it that was late for the command.
# codex-refuses: an answer has just begun as the next of them comes; codex-no-goals: its Goals are off, so
# nothing is told of one taken up; codex-new-ids: a copy's turns get new ids; codex-fork-late: the seconds a copy
# takes; codex-closes: the seconds after which the server closes a conversation nobody is on. codex-version is another
# version it says it is; codex-server: its server was started by somebody else, with the variables there, one a line;
# codex-hello-late: the seconds until its server greets who joins it. codex-mcp: it has an MCP server, linear, that
# wants a sign-in, whose browser comes back to a port the server has for it. codex-folders: it tells which folders a
# conversation works in, asks before it writes elsewhere, and its person's own settings add to its sandbox what stands
# there, as JSON; codex-no-folders: it takes none. codex-typed: what its sign-in waits for, on the page in a browser;
# with words in it, it comes to nothing for those.
# That its Terminal comes to show another conversation its server says first; then the program says that it shows none,
# draws, and says which. What is typed as it draws it reads at once, and takes three letters in a row for a paste, in
# which Return begins a line.
use strict;
use warnings;
use Cwd;
use Digest::SHA;
use Fcntl 'LOCK_EX';
use IO::Select;
use IO::Socket::INET;
use IO::Socket::UNIX;
use JSON::PP;
use MIME::Base64;
use POSIX;
use Time::HiRes;
$| = 1;
$SIG{PIPE} = 'IGNORE';
# Asked its version, as the Agents card and the bar ask it, it says it and is gone.
if ("@ARGV" eq '--version') { print 'codex-cli ', told('codex-version', '0.178.0'), "\n"; exit 0 }
my $json = JSON::PP->new->canonical->utf8;
my ($yes, $no) = (JSON::PP::true, JSON::PP::false);
# Codex asks the system where it runs: PWD may be the folder of who started it.
$ENV{PWD} = getcwd();
sub logged { open my $log, '>>', "$ENV{HOME}/codex.log" or return; print $log "@_\n"; close $log }
logged('argv', @ARGV);
logged('cwd', getcwd());
logged('ports', map { "$_=" . ($ENV{$_} // '') } qw(PORT MOONSHIP_PORT CONDUCTOR_PORT));
# A test's variables of a project begin with whose they are.
logged('holds', map { "$_=$ENV{$_}" } grep { $ENV{$_} =~ /^of-/ } sort keys %ENV);
my ($daemon) = "@ARGV" =~ /^app-server daemon (start|restart)$/;
if (!$daemon && grep { $_ eq 'app-server' } @ARGV) { exit 1 }
my $home = $ENV{CODEX_HOME} // "$ENV{HOME}/.codex";
my $socket = "$home/app-server-control/app-server-control.sock";
# At the other end of the link, as Moonship reaches it: the way to the link may be longer than a socket's path can be.
sub reached { return IO::Socket::UNIX->new(Peer => readlink($socket) // $socket) }
# Settings of its own give it a server of its own, unless it is told which one to join.
my $alone = grep({ $_ eq '--no-daemon' } @ARGV) || grep({ $_ eq '-c' } @ARGV) && !grep { $_ eq '--remote' } @ARGV;
# Where the server runs in the background already, its program is one more client of it: it shows, and serves
# nothing.
my $joins = !$daemon && !$alone && -e "$home/stand-in-server.pid" && reached();
# Started with other options it does not tell how to resume what it shows.
my $mute = grep { /^-/ && $_ ne '--no-daemon' } @ARGV;
# Such a one may stand behind the conversation it goes on with.
@ARGV = grep { $_ ne '--search' } @ARGV;
# `-C DIR`: that is where it works.
if (my ($at) = grep { $ARGV[$_] eq '-C' } 0 .. $#ARGV) { chdir((splice @ARGV, $at, 2)[1]) or die "no such folder: $!"; logged('works in', getcwd()) }
$ENV{PWD} = getcwd();
my ($project) = $ENV{PWD} =~ m{([^/]+)/*$};
$project //= '/';
my ($count, $asked, @later, @clients, %threads, $thread, %asks, $listener) = (0, 0);
my ($typed, $old, $planned, $here, $next, %locks, %records) = ('', 0, 0, 1);
# The conversation a program in a Terminal that joined the server began there.
my $there;
# Where a sign-in's browser comes back to, for whom, and whether one came.
my ($returns, $signs, $signed);
# The sign-in of its own account that waits for its page.
my $login;
# Told /new in a Terminal joined at the server: what is said next begins another, whose id it has already. And what
# the one begun so is called.
my ($anew, $called) = (0);
# Told to end: once no turn runs.
my $leaves = 0;
my $draws = !$daemon && !$joins && -e "$ENV{HOME}/codex-draws";
# What its Terminal is at: another conversation is asked for (1) or drawn (2), a paste, keys not read yet, the rows drawn
# over the cursor, and when it took what it read for a paste.
my ($swaps, $pasting, $input, $up, $taken) = (0, 0, '', undef, 0);
sub policy { open my $file, '<', "$ENV{HOME}/codex-policy" or return (); local $/; return (shell_environment_policy => $json->decode(<$file>)) }
# The folders of a conversation, its own first: a copy has no other unless it is told so.
sub roots { my ($t) = @_; return @{ $t->{roots} // [$t->{cwd} // $ENV{PWD}] } }
sub folders {
    my ($t) = @_;
    open my $file, '<', "$ENV{HOME}/codex-folders" or return ();
    local $/;
    my ($theirs, $own, @others) = ($json->decode(<$file>), roots($t));
    return (runtimeWorkspaceRoots => [$own, @others], sandbox => { type => 'workspaceWrite', networkAccess => $no, excludeTmpdirEnvVar => $no, excludeSlashTmp => $no, %$theirs, writableRoots => [@others, @{ $theirs->{writableRoots} // [] }] });
}
sub may_write { my ($t, $at) = @_; 1 while $at =~ s{/[^/]+/\.\.(?=/)}{}; return grep { index($at, "$_/") == 0 } roots($t) }
sub told { my ($name, $else) = @_; open my $file, '<', "$ENV{HOME}/$name" or return $else; my $said = <$file>; return defined $said && $said =~ /([\d.]+)/ ? $1 : $else }

sub ms { int(Time::HiRes::time() * 1000) }
# Whether the files before the turn of conversation $id that began at $since are kept by now, as the Core's program
# keeps them in a repository: what it says of the conversation tells of work since then. A real agent has an answer to
# wait for before it changes a file; a stand-in waits for this, however busy the computer is, for 8 seconds at most.
# Of a project with several repositories, for those of each: `repositories` in its home says how many it has.
sub files_kept {
    my ($top, $id, $since) = @_;
    1 while !-e "$top/.git" && $top =~ s{/[^/]*$}{};
    my $several = told('repositories', 0);
    return 1 if !$several && !-e "$top/.git" || Time::HiRes::time() * 1000 > $since + 8000;
    my ($said) = glob('"' . ($ENV{XDG_STATE_HOME} // "$ENV{HOME}/.local/state") . "/moonship/chats/files\"/*-$id.json");
    open my $file, '<', $said // '' or return 0;
    return ($several || 1) <= grep { $_ >= $since } map { /"from":([\d.]+)/g } <$file>;
}
# A message `checks EXIT LINE` has a stand-in tell of a command it does not run: it printed what `printed` in its
# home holds, and while `changes` is there a file of its folder changes after it.
sub printed { open my $from, '<', "$ENV{HOME}/printed" or return "done\n"; local $/; return scalar <$from> }
sub changed { my ($folder) = @_; return unless -e "$ENV{HOME}/changes"; select undef, undef, undef, 0.05; open my $to, '>', "$folder/later.txt" or die "later.txt: $!"; print $to Time::HiRes::time(), "\n"; close $to }
sub after { push @later, [Time::HiRes::time() + $_[0], $_[1]]; @later = sort { $a->[0] <=> $b->[0] } @later }
# Troubles of a server that was started again, as files in HOME too: codex-restores: it has open what it had;
# codex-unread: a conversation that is no sub-agent's cannot be read; codex-reads-late, codex-turns-late: the seconds
# until it says what one is, or which turns a sub-agent's has. codex-start-late: the seconds until a conversation is
# begun; codex-mute: how a sub-agent's turn ended is told to nobody.
# At once, or after the seconds that such a file says.
sub late { my ($name, $does) = @_; my $late = told($name, 0); return $late ? after($late, $does) : $does->() }
# An id says when it was made.
sub uuid { my $at = ms(); sprintf '%08x-%04x-71e3-adb7-%06x%06x', $at >> 16, $at & 0xffff, $$ % 0x1000000, ++$count }
sub shown { my ($text) = @_; $text =~ s/\n/\r\n/g; undrawn(); print "$text\r\n"; drawn() }
# Its prompt, under all it printed: words not sent stand in it, else a dim suggestion, with a hint under that.
sub undrawn { return if !defined $up; print "\r", ($up ? "\e[${up}A" : ''), "\e[J"; $up = undef }
sub drawn {
    return if !$draws;
    undrawn();
    if (%asks || $planned == 2) { print "\r\n\xe2\x80\xba 1. Yes\r\n  2. No\e[?25l"; $up = 2; return }
    my @rows = ('', $thread && $thread->{turn} ? ("\xe2\x80\xa2 Working (0s \xe2\x80\xa2 esc to interrupt)", '') : ());
    my @words = split /\n/, $typed, -1;
    @words = ('') if !@words;
    print join("\r\n", @rows, "\xe2\x80\xba " . ($typed eq '' ? "\e[2mAsk Codex to do anything\e[22m" : join("\r\n  ", @words)), '', $typed eq '' ? "\e[2m  \xe2\x86\x90 for agents \xc2\xb7 ? for shortcuts\e[22m" : ''), "\e[2A\r\e[", 2 + length $words[-1], 'C', "\e[?25h";
    $up = @rows + @words - 1;
}
sub status {
    my ($state) = @_;
    print "\e]7501;state=$state:app=codex\e\\";
    titled($state =~ /^working/ ? "\xe2\xa0\x8b " : $state =~ /^blocked/ ? '[ ! ] Action Required | ' : '');
}
# Its title names the conversation it shows, once something was said.
sub titled {
    my ($sign) = @_;
    my $name = $thread ? $thread->{called} : $joins && !$anew ? $called // (grep({ $_ eq 'resume' } @ARGV) ? last_name($ARGV[-1]) : undef) : undef;
    if (defined $name) { $name = join ' ', split ' ', $name; $name = substr($name, 0, 45) . '...' if length $name > 48 }
    print "\e]0;$sign" . (defined $name ? "$name | $project" : $project) . "\a";
}
# What Codex keeps on the disk: a record of each conversation, by the day, whose first line tells the
# folder, and a line for each name. A server of its own holds the lock of what it has open.
sub name { my ($t, $name) = @_; $t->{name} = $name; open my $names, '>>', "$home/session_index.jsonl" or die "no names: $!"; print $names $json->encode({ id => $t->{id}, thread_name => $name, updated_at => 'now' }), "\n"; close $names }
sub last_name { my ($id) = @_; open my $names, '<', "$home/session_index.jsonl" or return undef; my ($last) = grep { $_->{id} eq $id } reverse map { $json->decode($_) } <$names>; return $last ? $last->{thread_name} : undef }
sub renamed { my ($t, $name) = @_; name($t, $t->{called} = $name); note($t, 'thread/name/updated', threadName => $name) }
sub recorded {
    my ($id, $cwd) = @_;
    my (undef, undef, undef, $day, $month, $year) = localtime;
    my $at = "$home/sessions";
    mkdir $_ for $home, $at;
    mkdir $at .= "/$_" for $year + 1900, sprintf('%02d', $month + 1), sprintf('%02d', $day);
    open my $record, '>', $records{$id} = "$at/rollout-2026-12-17T20-43-40-$id.jsonl" or die "no record: $!";
    print $record $json->encode({ type => 'session_meta', payload => { id => $id, cwd => $cwd // $ENV{PWD} } }), "\n";
    close $record;
    return unless $alone;
    mkdir "$home/thread-writer-locks";
    open $locks{$id}, '>', "$home/thread-writer-locks/$id.lock" or die "no lock: $!";
}
# Its record says when a turn begins and ends.
sub goes { my ($t, $what) = @_; my $at = $records{ $t->{id} } or return; open my $record, '>>', $at or return; print $record $json->encode({ type => 'event_msg', payload => { type => $what } }), "\n"; close $record }
# For a moment it says none when it comes to show another.
sub titled_anew { my $t = $thread; $thread = undef; titled(''); $thread = $t }
sub report {
    my ($more) = @_;
    return if $mute || !defined $ENV{OSC7577_TOKEN};
    my $body = "pid=$$:time=" . time . ":$more";
    print "\e]7577;$body:mac=" . Digest::SHA::sha256_hex("$body:$ENV{OSC7577_TOKEN}") . "\e\\";
}
sub tells { my ($t) = @_; report('argv=' . join ',', map { encode_base64($_, '') } 'codex', 'resume', $t->{id}, $alone ? '--no-daemon' : ()) }

# The server's side: frames, and what goes to each client.
sub frame {
    my ($kind, $body) = @_;
    my $n = length $body;
    return pack('CC', 0x80 | $kind, $n) . $body if $n < 126;
    return pack('CCn', 0x80 | $kind, 126, $n) . $body if $n < 65536;
    return pack('CCNN', 0x80 | $kind, 127, 0, $n) . $body;
}
# One that asked and is gone by the time of the answer is told nothing: Perl would warn of its closed socket in the
# Terminal, right in the prompt.
sub give {
    my ($client, $message) = @_;
    return if !$client->{sock}->opened;
    my $bytes = frame(1, $json->encode($message));
    $client->{sock}->blocking(1);
    while (length $bytes) { my $n = syswrite $client->{sock}, $bytes; last unless $n; substr $bytes, 0, $n, '' }
    $client->{sock}->blocking(0);
}
# Everyone hears of a conversation begun after they came, and of those they joined.
# Whether one works, 0.179 tells all.
sub hears { my ($client, $t, $method) = @_; $client->{joined}{ $t->{id} } || $client->{since} <= $t->{n} || $draws && ($method // '') eq 'thread/status/changed' }
sub note {
    my ($t, $method, %params) = @_;
    give($_, { method => $method, params => { threadId => $t->{id}, %params } }) for grep { $_->{up} && hears($_, $t, $method) } @clients;
}
sub begun { my ($name, %more) = @_; my $id = $more{parent} ? uuid() : $next; recorded($id, $more{cwd}) unless $more{unsaid}; $threads{$id} = { id => $id, n => ++$count, name => $name, items => [], turns => [], open => {}, loaded => $here, model => 'gpt-6.3-astra', effort => 'high', mode => 'default', $draws ? (approval => 'on-request', reviewer => 'user', sandbox => { type => 'workspaceWrite' }) : (), %more } }
# Told all who are on a conversation as anyone takes it up.
sub goal { my ($t) = @_; note($t, 'thread/goal/cleared') if $draws && !-e "$ENV{HOME}/codex-no-goals" }
sub shown_turn { my ($turn) = @_; return { map { $_ => $turn->{$_} } qw(id status error startedAt completedAt durationMs rootTurnId) } }
sub activity { my ($t) = @_; return { type => $t->{turn} ? 'active' : 'idle', $t->{turn} ? (activeFlags => []) : () } }

sub started { my ($t, $item) = @_; $item->{id} //= uuid(); $t->{open}{ $item->{id} } = { item => $item, turn => $t->{turn}{id}, began => ms() }; note($t, 'item/started', turnId => $t->{turn}{id}, item => $item, startedAtMs => ms()); return $item }
sub done {
    my ($t, $item) = @_;
    my $open = delete $t->{open}{ $item->{id} } // { turn => $t->{turn}{id}, began => ms() };
    push @{ $t->{items} }, { turnId => $open->{turn}, item => $item, startedAtMs => $open->{began}, completedAtMs => ms() };
    note($t, 'item/completed', turnId => $open->{turn}, item => $item, completedAtMs => ms());
}
sub grows { my ($t, $item, $more) = @_; $item->{text} .= $more; note($t, 'item/' . ($item->{type} eq 'plan' ? 'plan' : 'agentMessage') . '/delta', turnId => $t->{turn}{id}, itemId => $item->{id}, delta => $more) }
sub says { my ($t, $text, $type) = @_; my $item = started($t, { type => $type // 'agentMessage', text => '' }); grows($t, $item, $_) for split /(?<= )/, $text; done($t, $item); shown("• $text") if $t == $thread }
sub person { my ($t, $content, $uuid) = @_; logged('said', $t->{id}, map { $_->{text} // '' } @$content) if $draws; my $item = started($t, { type => 'userMessage', clientId => $uuid, content => $content }); done($t, $item); shown('› ' . join ' ', map { $_->{text} // "[$_->{type}]" } @$content) if $t == $thread }
sub ended {
    my ($t, $how, $why, $info) = @_;
    my $turn = delete $t->{turn} or return;
    @$turn{qw(status completedAt durationMs error)} = ($how, time, ms() - $turn->{began}, defined $why ? { message => $why, codexErrorInfo => $info } : undef);
    delete $t->{open}{$_} for grep { $t->{open}{$_}{item}{type} ne 'commandExecution' } keys %{ $t->{open} };
    resolved($_) for grep { $asks{$_}{t} == $t } keys %asks;
    note($t, 'thread/status/changed', status => activity($t));
    note($t, 'thread/tokenUsage/updated', turnId => $turn->{id}, tokenUsage => { last => { totalTokens => 1234 }, modelContextWindow => 272000 });
    note($t, 'turn/completed', turn => shown_turn($turn)) unless $t->{parent} && -e "$ENV{HOME}/codex-mute";
    goes($t, $how eq 'interrupted' ? 'turn_aborted' : 'task_complete');
    return if $t != $thread;
    if ($how eq 'completed' && $planned && $t->{mode} eq 'plan') { $planned = 2; shown('Implement this plan?') }
    tells($t) if delete $t->{back};
    status('done');
    drawn();
}
sub begins {
    my ($t, $content, $uuid) = @_;
    my $first = !@{ $t->{turns} };
    # Codex keeps a record of a conversation once something was said there.
    recorded($t->{id}, $t->{cwd}) if delete $t->{unsaid};
    if ($t->{turn}) {
        # Read in the turn that runs: what it was saying is left.
        delete $t->{open}{$_} for grep { $t->{open}{$_}{item}{type} ne 'commandExecution' } keys %{ $t->{open} };
        person($t, $content, $uuid);
    } else {
        $t->{turn} = { id => uuid(), status => 'inProgress', startedAt => time, began => ms(), rootTurnId => $t->{root} };
        push @{ $t->{turns} }, $t->{turn};
        note($t, 'thread/status/changed', status => activity($t));
        note($t, 'turn/started', turn => shown_turn($t->{turn}));
        goes($t, 'task_started');
        status('working') if $t == $thread;
        person($t, $content, $uuid);
        tells($t) if $first && $t == $thread;
    }
    my $turn = $t->{turn};
    after(0.02, sub { acts($t, join('', map { $_->{text} // '' } @$content)) if ($t->{turn} // 0) == $turn });
    return $turn->{id};
}

# What it asks: the first answer counts, from a client or from its own keys.
sub asks {
    my ($t, $method, $words, $params, $then) = @_;
    my $id = $asked++;
    $asks{$id} = { id => $id, t => $t, method => $method, params => { threadId => $t->{id}, turnId => $t->{turn}{id}, %$params }, then => $then };
    give($_, { id => $id, method => $method, params => $asks{$id}{params} }) for grep { $_->{up} && hears($_, $t) } @clients;
    shown($words);
    status('blocked:kind=permission');
}
sub resolved { my ($id) = @_; my $ask = delete $asks{$id} or return; note($ask->{t}, 'serverRequest/resolved', requestId => $id); status('working') if !%asks; return $ask }
sub answered { my ($id, $result, $by) = @_; my $ask = resolved($id) or return; logged('answer', $by, $json->encode($result)); shown('answered'); $ask->{then}->($result) }
sub decided { ($_[0]{decision} // '') =~ /^accept/ || ref($_[0]{decision}) }

sub command {
    my ($t, $line, $asks, $then) = @_;
    my $item = started($t, { type => 'commandExecution', id => uuid(), command => "/bin/zsh -lc '$line'", commandActions => [{ type => 'unknown', command => $line }], status => 'inProgress', aggregatedOutput => undef });
    my $run = sub {
        note($t, 'item/commandExecution/outputDelta', turnId => $t->{turn}{id}, itemId => $item->{id}, delta => "ran $line\n");
        done($t, { %$item, status => 'completed', aggregatedOutput => "ran $line\n", exitCode => 0, durationMs => 1200 });
        $then->();
    };
    return $run->() unless $asks;
    my $words = "Would you like to run the following command?\n" . ($t == $thread ? '' : "Thread: $t->{nick}\n") . "\$ $line";
    asks($t, 'item/commandExecution/requestApproval', $words, { itemId => $item->{id}, command => $item->{command}, reason => 'To measure it', availableDecisions => ['accept', { acceptWithExecpolicyAmendment => { execpolicy_amendment => [split ' ', $line] } }, 'cancel'] }, sub {
        return $run->() if decided($_[0]);
        done($t, { %$item, status => 'declined' });
        ended($t, 'interrupted');
    });
}
sub acts {
    my ($t, $text) = @_;
    my ($word, $rest) = $text =~ /^(\S+)\s*(.*)/s ? ($1, $2) : ('', '');
    my $end = sub { says($t, 'Finished.'); ended($t, 'completed') };
    if ($word eq 'slow') {
        my ($turn, $item, $n, $more) = ($t->{turn}, started($t, { type => 'agentMessage', text => '' }), 0);
        $more = sub {
            return if ($t->{turn} // 0) != $turn || !$t->{open}{ $item->{id} };
            # Told to end by the test, it ends by itself, done, and not before it said a word.
            if ($n && unlink "$home/stand-in-end") { done($t, $item); return ended($t, 'completed') }
            grows($t, $item, 'word' . $n++ . ' '); after(0.02, $more);
        };
        return $more->();
    }
    return command($t, $rest, 0, $end) if $word eq 'run';
    return command($t, $rest, 1, $end) if $word eq 'approve';
    if ($word eq 'really') {
        # Run for real, as Codex runs what it runs: below its server, for this conversation.
        local $ENV{CODEX_THREAD_ID} = $t->{id};
        open my $ran, '-|', '/bin/sh', '-c', "$rest 2>&1" or die "cannot run: $!";
        local $/;
        says($t, 'It said: ' . (<$ran> // ''));
        return ended($t, 'completed');
    }
    if ($word eq 'behind') {
        started($t, { type => 'commandExecution', id => 'behind-1', command => $rest, commandActions => [], status => 'inProgress' });
        return $end->();
    }
    if ($word eq 'edit') {
        my $item = started($t, { type => 'fileChange', status => 'inProgress', changes => [{ path => "$ENV{PWD}/notes.txt", kind => { type => 'add' }, diff => "Hello\nthere\n" }] });
        return asks($t, 'item/fileChange/requestApproval', 'Would you like to make the following edits?', { itemId => $item->{id}, reason => undef }, sub {
            done($t, { %$item, status => decided($_[0]) ? 'completed' : 'declined' });
            $end->();
        });
    }
    if ($word eq 'checks') {
        my ($exit, $line) = split / /, $rest, 2;
        my $folder = $t->{cwd} // $ENV{PWD};
        my $item = started($t, { type => 'commandExecution', id => uuid(), command => "/bin/zsh -lc '$line'", cwd => $folder, commandActions => [{ type => 'unknown', command => $line }], status => 'inProgress', aggregatedOutput => undef });
        my $since = Time::HiRes::time();
        my ($turn, $does) = ($t->{turn});
        $does = sub {
            my $waited = Time::HiRes::time() - $since;
            return after(0.05, $does) if $waited < 0.4 || !files_kept($folder, $t->{id}, $turn->{began});
            return if ($t->{turn} // 0) != $turn;
            done($t, { %$item, status => $exit ? 'failed' : 'completed', aggregatedOutput => printed(), exitCode => 0 + $exit, durationMs => 1200 });
            changed($folder);
            after(0.1, sub { says($t, "ran $line"); ended($t, 'completed') });
        };
        return $does->();
    }
    if ($word eq 'writes') {
        # Writes files of its folder, a comma between two; while `holds` is in its home the turn goes on.
        my @files = map { [split / /, $_, 2] } split /, /, $rest;
        my ($path, $words) = @{ $files[-1] };
        my ($turn, $since, $ends, $does) = ($t->{turn}, Time::HiRes::time());
        my $folder = $t->{cwd} // $ENV{PWD};
        my $at = "$folder/$path";
        my $writes = sub { for (@files) { open my $to, '>', "$folder/$_->[0]" or die "$_->[0]: $!"; print $to "$_->[1]\n"; close $to } after(0.1, $ends) };
        $ends = sub { return if ($t->{turn} // 0) != $turn; return after(0.05, $ends) if -e "$ENV{HOME}/holds"; says($t, "wrote $words"); ended($t, 'completed') };
        $does = sub {
            return after(0.05, $does) if Time::HiRes::time() < $since + 0.4 || !files_kept($folder, $t->{id}, $turn->{began});
            return $writes->() if !-e "$ENV{HOME}/codex-folders" || may_write($t, $at);
            my $item = started($t, { type => 'fileChange', status => 'inProgress', changes => [{ path => $at, kind => { type => 'update' }, diff => "$words\n" }] });
            asks($t, 'item/fileChange/requestApproval', 'Would you like to make the following edits?', { itemId => $item->{id}, reason => undef }, $writes);
        };
        return $does->();
    }
    if ($word eq 'question') {
        my $asked = [{ id => 'q1', header => 'Colour', question => 'Which colour?', isOther => $yes, isSecret => $rest eq 'secret' ? $yes : $no, options => [{ label => 'Red', description => 'Warm' }, { label => 'Blue', description => 'Cold' }] }];
        return asks($t, 'item/tool/requestUserInput', 'Which colour?', { itemId => uuid(), questions => $asked }, sub { says($t, 'Answers: ' . $json->encode($_[0]{answers})); ended($t, 'completed') });
    }
    if ($word eq 'server') {
        # An MCP server asks the person: a form, and one that no chat shows.
        my %asks = (
            form => { message => 'Who is it for?', requestedSchema => { type => 'object', properties => { name => { type => 'string', title => 'Name' } }, required => ['name'] } },
            nested => { message => 'Where?', requestedSchema => { type => 'object', properties => { where => { type => 'object' } } } },
        );
        return asks($t, 'mcpServer/elicitation/request', $asks{$rest}{message}, { serverName => 'asker', mode => 'form', %{ $asks{$rest} } }, sub { says($t, 'The server heard: ' . $_[0]{action}); ended($t, 'completed') });
    }
    if ($word eq 'spawn') {
        my $child = begun(undef, parent => $t->{id}, nick => 'Turing', root => $t->{turn}{id});
        done($t, { type => 'collabAgentToolCall', id => uuid(), tool => 'spawnAgent', status => 'completed', prompt => $rest, receiverThreadIds => [$child->{id}], agentsStates => {} });
        begins($child, [{ type => 'text', text => $rest }], undef);
        return $end->();
    }
    if ($word eq 'plan') {
        # `plan with words`: those are one message with it, which ends after it.
        my $around = $rest eq 'with words' && started($t, { type => 'agentMessage', text => '' });
        grows($t, $around, 'So I would do it.') if $around;
        $planned = 1; says($t, "# Plan\n- One\n- Two\n", 'plan');
        if ($around) { done($t, $around); shown("• $around->{text}") if $t == $thread }
        return ended($t, 'completed');
    }
    if ($word eq 'fail') { return ended($t, 'failed', 'The model is at capacity.') }
    if ($word eq 'limit') {
        # The plan is used up, and starts anew after so many seconds.
        my $full = { limitId => 'codex', planType => 'pro', primary => { usedPercent => 100, windowDurationMins => 300, resetsAt => time + $rest } };
        give($_, { method => 'account/rateLimits/updated', params => { rateLimits => $full } }) for grep { $_->{up} } @clients;
        return ended($t, 'failed', "You've hit your usage limit.", 'usageLimitExceeded');
    }
    if ($word eq 'look') { done($t, { type => 'imageView', id => uuid(), path => $rest }); return $end->() }
    says($t, "You said: $text");
    ended($t, 'completed');
}
sub settings { my ($t) = @_; return { $t->{approval} ? (approvalPolicy => $t->{approval}, approvalsReviewer => $t->{reviewer}, sandboxPolicy => $t->{sandbox}) : (), model => $t->{model}, effort => $t->{effort}, exists $t->{tier} ? (serviceTier => $t->{tier}) : (), collaborationMode => { mode => $t->{mode}, settings => { model => $t->{model}, reasoning_effort => $t->{effort} } } } }
sub chosen {
    my ($t, $params) = @_;
    $t->{model} = $params->{model} if defined $params->{model};
    $t->{effort} = $params->{effort} if defined $params->{effort};
    $t->{tier} = $params->{serviceTier} if defined $params->{serviceTier};
    if ($draws) { $t->{ $_->[0] } = $params->{ $_->[1] } for grep { defined $params->{ $_->[1] } } ['approval', 'approvalPolicy'], ['reviewer', 'approvalsReviewer'], ['sandbox', 'sandboxPolicy'] }
    if (my $mode = $params->{collaborationMode}) { $t->{mode} = $mode->{mode}; $t->{effort} = $mode->{settings}{reasoning_effort} }
    note($t, 'thread/settings/updated', threadSettings => settings($t));
}
sub page {
    my ($params, @all) = @_;
    my $at = $params->{cursor} // 0;
    my $limit = $params->{limit} // 25;
    $limit = 100 if $limit > 100;
    @all = reverse @all if ($params->{sortDirection} // 'asc') eq 'desc';
    my @page = @all[$at .. ($at + $limit - 1 > $#all ? $#all : $at + $limit - 1)];
    return { data => \@page, nextCursor => $at + $limit > $#all ? undef : '' . ($at + $limit) };
}
# A sign-in's browser is back: Codex says how it ended, whoever asked for it.
sub returned {
    my $sock = $returns->accept or return;
    my $asked = <$sock> // return;
    while (my $line = <$sock>) { last if $line =~ /^\s*$/ }
    print $sock "HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    close $sock;
    return logged('returned elsewhere', $asked) if $asked !~ m{^GET /callback/k1\?\S*\bstate=s1\b};
    $signed = $asked =~ /\bcode=/;
    my $why = $asked =~ /\berror=(\w+)/ ? $1 : undef;
    undef $returns;
    my $client = delete $signs->{client};
    give($client, { method => 'mcpServer/oauthLogin/completed', params => { %$signs, success => $signed ? $yes : $no, error => $why } });
}
sub thread_of { my ($t) = @_; return { id => $t->{id}, cwd => $t->{cwd} // $ENV{PWD}, name => $t->{name}, status => activity($t), parentThreadId => $t->{parent}, forkedFromId => $t->{from}, agentNickname => $t->{nick}, source => 'vscode' } }

sub hear {
    my ($client, $in) = @_;
    my ($method, $id, $params) = ($in->{method}, $in->{id}, $in->{params} // {});
    if (!defined $method) { return defined $id && $asks{$id} ? answered($id, $in->{result} // {}, 'chat') : undef }
    my $ok = sub { give($client, { id => $id, result => $_[0] }) };
    my $not = sub { give($client, { id => $id, error => { code => $_[0], message => $_[1] } }) };
    if ($method eq 'initialize') { $client->{up} = 1; $client->{since} = $count + 1; return $ok->({ userAgent => "stand-in/0.178.0 ($params->{clientInfo}{name}; $params->{clientInfo}{version})" }) }
    if ($method eq 'initialized') { return }
    logged($method, $params->{threadId} // '', map { defined $params->{$_} ? "$_=" . (ref $params->{$_} ? $json->encode($params->{$_}) : $params->{$_}) : () } qw(lastTurnId clientUserMessageId input collaborationMode model effort serviceTier turnId limit cwd approvalPolicy sandbox approvalsReviewer sandboxPolicy name config runtimeWorkspaceRoots items)) unless $method =~ m{^thread/(items|turns)/list$};
    if ($method eq 'thread/loaded/list') { return $ok->({ data => [map { $_->{id} } sort { $a->{n} <=> $b->{n} } grep { $_->{loaded} } values %threads], nextCursor => undef }) }
    if ($method eq 'model/list') {
        my @efforts = map { { reasoningEffort => $_ } } qw(low medium high);
        # `switches` in its home: its first model answers faster for more.
        my @tiers = -e "$ENV{HOME}/switches" ? (serviceTiers => [{ id => 'priority', name => 'Fast', description => '1.5x speed, increased usage' }]) : ();
        return $ok->({ data => [{ id => 'gpt-6.3-astra', model => 'gpt-6.3-astra', displayName => 'GPT-6.3-Astra', description => 'Our most capable', hidden => $no, supportedReasoningEfforts => \@efforts, defaultReasoningEffort => 'low', @tiers }, { id => 'gpt-6-mini', model => 'gpt-6-mini', displayName => 'GPT-6-Mini', hidden => $no, supportedReasoningEfforts => [$efforts[0]], defaultReasoningEffort => 'low' }] });
    }
    if ($params->{runtimeWorkspaceRoots} && -e "$ENV{HOME}/codex-no-folders") { return $not->(-32600, "$method.runtimeWorkspaceRoots requires experimentalApi capability") }
    if (grep { !m{^/} } @{ $params->{runtimeWorkspaceRoots} // [] }) { return $not->(-32600, 'invalid runtimeWorkspaceRoots: path is not absolute') }
    if ($params->{config} && -e "$ENV{HOME}/codex-no-config") { return $not->(-32600, 'Invalid request: unknown field `config`: ' . $json->encode($params->{config})) }
    if ($method eq 'config/read') { return $ok->({ config => { model => 'gpt-6.3-astra', model_reasoning_effort => 'high', policy() } }) }
    # What `moonship usage` asks, as 0.178 answered it, without the ids.
    if ($method eq 'account/rateLimits/read') {
        return $not->(-32600, 'codex account authentication required to read rate limits') if -e "$ENV{HOME}/codex-signed-out";
        return $ok->({ rateLimits => { limitId => 'codex', primary => { usedPercent => 100, windowDurationMins => 10080, resetsAt => 1797887892 }, secondary => undef, planType => 'pro' }, accountId => 'stand-in' });
    }
    if ($method eq 'getAuthStatus') { return $ok->({ authMethod => -e "$ENV{HOME}/codex-signed-out" ? undef : 'chatgpt', authToken => undef, requiresOpenaiAuth => $yes }) }
    # Its own sign-in, as 0.180 has it: all who are on the server hear how it ended, and it works with that at once.
    if ($method eq 'account/login/start') {
        my $mine = $login = uuid();
        my $over = sub {
            my ($why) = @_;
            undef $login;
            unlink "$ENV{HOME}/codex-signed-out" if !defined $why;
            give($_, { method => 'account/login/completed', params => { loginId => $mine, success => defined $why ? $no : $yes, error => $why } }) for grep { $_->{up} } @clients;
        };
        my $waits;
        $waits = sub {
            return if ($login // '') ne $mine;
            open my $typed, '<', "$ENV{HOME}/codex-typed" or return after(0.02, $waits);
            my $why = <$typed>;
            close $typed;
            unlink "$ENV{HOME}/codex-typed";
            $over->($why);
        };
        after(0.02, $waits);
        return $ok->($params->{type} eq 'chatgptDeviceCode' ? { type => $params->{type}, loginId => $mine, verificationUrl => 'https://auth.openai.com/codex/device', userCode => 'LAB1-23456' } : { type => $params->{type}, loginId => $mine, authUrl => 'https://auth.openai.com/oauth/authorize?redirect_uri=http%3A%2F%2Flocalhost%3A1455%2Fauth%2Fcallback' });
    }
    if ($method eq 'account/login/cancel') {
        my $known = defined $login && $params->{loginId} eq $login;
        undef $login if $known;
        $ok->({ status => $known ? 'canceled' : 'notFound' });
        give($client, { method => 'account/login/completed', params => { loginId => $params->{loginId}, success => $no, error => 'Login was not completed' } }) if $known;
        return;
    }
    if ($method eq 'thread/start') {
        $next = uuid();
        my $t = begun(undef, cwd => $params->{cwd} // getcwd(), roots => $params->{runtimeWorkspaceRoots});
        $t->{model} = $params->{model} if defined $params->{model};
        $client->{joined}{ $t->{id} } = 1;
        return late('codex-start-late', sub {
            $ok->({ thread => thread_of($t), model => $t->{model}, reasoningEffort => $t->{effort}, collaborationMode => settings($t)->{collaborationMode}, folders($t) });
            note($t, 'thread/started', thread => thread_of($t));
        });
    }
    if ($method eq 'mcpServerStatus/list') {
        my @servers = -e "$ENV{HOME}/codex-mcp" ? { name => 'linear', $signed ? (runtimeStatus => 'connected') : (), authStatus => $signed ? 'oAuth' : 'notLoggedIn', tools => $signed ? { find => { name => 'find' } } : {} } : ();
        return $ok->({ data => \@servers, nextCursor => undef });
    }
    if ($method eq 'mcpServer/oauth/login') {
        $returns = IO::Socket::INET->new(LocalAddr => '127.0.0.1', LocalPort => 0, Listen => 5) or die "a port: $!";
        $signs = { client => $client, name => $params->{name}, threadId => $params->{threadId}, loginId => 'k1' };
        return $ok->({ loginId => 'k1', authorizationUrl => 'https://login.example/authorize?redirect_uri=http%3A%2F%2F127.0.0.1%3A' . $returns->sockport . '%2Fcallback%2Fk1&state=s1' });
    }
    # A conversation is on the disk from its first turn on.
    my $t = $threads{ $params->{threadId} // '' };
    $t = undef if $t && $method eq 'thread/resume' && !@{ $t->{turns} } && !$client->{joined}{ $t->{id} };
    $t or return defined $id ? $not->(-32600, $method eq 'thread/resume' ? "no rollout found for thread id $params->{threadId}" : 'thread not found') : undef;
    if ($method eq 'thread/read') {
        return $not->(-32603, 'failed to read thread') if !$t->{parent} && -e "$ENV{HOME}/codex-unread";
        return late('codex-reads-late', sub { $ok->({ thread => thread_of($t) }) });
    }
    # A copy of it up to a turn is a conversation of its own, with Codex's
    # own settings where none are said.
    if ($method eq 'thread/fork') {
        my $upto = $params->{lastTurnId};
        return $not->(-32600, "turn not found: $upto") if defined $upto && !grep { $_->{id} eq $upto } @{ $t->{turns} };
        my $forks = sub {
            $next = uuid();
            my (@turns, %ids);
            for my $turn (@{ $t->{turns} }) {
                push @turns, { %$turn, -e "$ENV{HOME}/codex-new-ids" ? (id => uuid()) : () };
                $ids{ $turn->{id} } = $turns[-1]{id};
                last if defined $upto && $turn->{id} eq $upto;
            }
            my @items = map { { %$_, turnId => $ids{ $_->{turnId} } } } grep { $ids{ $_->{turnId} } } @{ $t->{items} };
            my $copy = begun($t->{name}, cwd => $params->{cwd} // getcwd(), called => $t->{called}, turns => \@turns, items => \@items, from => $t->{id}, roots => $params->{runtimeWorkspaceRoots}, $t->{approval} ? (approval => $t->{approval}) : ());
            name($copy, $t->{name}) if $draws && defined $t->{name};
            $copy->{model} = $params->{model} if defined $params->{model};
            $client->{joined}{ $copy->{id} } = 1;
            $ok->({ thread => thread_of($copy), model => $copy->{model}, reasoningEffort => $copy->{effort}, %{ settings($copy) }, folders($copy) });
            note($copy, 'thread/started', thread => thread_of($copy)) if $draws;
            goal($copy);
        };
        return late('codex-fork-late', $forks);
    }
    if ($method eq 'thread/archive') { $t->{loaded} = 0; $t->{archived} = $yes; return $ok->({}) }
    if ($method eq 'thread/name/set') { renamed($t, $params->{name}); return $ok->({}) }
    if ($method eq 'thread/inject_items') { return $ok->({}) }
    if ($method eq 'thread/resume') {
        $client->{joined}{ $t->{id} } = 1;
        $t->{loaded} = 1 if $draws;
        $ok->({ thread => thread_of($t), model => $t->{model}, reasoningEffort => $t->{effort}, %{ settings($t) }, folders($t) });
        goal($t);
        # What goes on is told again, whole; and what waits for an answer.
        give($client, { method => 'item/started', params => { threadId => $t->{id}, turnId => $_->{turn}, item => $_->{item}, startedAtMs => $_->{began} } }) for grep { $_->{item}{type} ne 'commandExecution' } values %{ $t->{open} };
        give($client, { id => $_->{id}, method => $_->{method}, params => $_->{params} }) for grep { $_->{t} == $t } map { $asks{$_} } sort { $a <=> $b } keys %asks;
        return;
    }
    if ($method eq 'thread/turns/list') {
        my $tells = sub { $ok->(page($params, map { shown_turn($_) } @{ $t->{turns} })) };
        return $t->{parent} ? late('codex-turns-late', $tells) : $tells->();
    }
    if ($method eq 'thread/items/list') {
        return $not->(-32600, 'Invalid request: unknown variant `thread/items/list`') if $old;
        my @on = map { { turnId => $_->{turn}, item => $_->{item}, startedAtMs => $_->{began}, completedAtMs => undef } } grep { $_->{item}{type} eq 'commandExecution' } values %{ $t->{open} };
        return $ok->(page($params, @{ $t->{items} }, @on));
    }
    if ($method eq 'thread/backgroundTerminals/clean') { logged("$method $t->{id} open=" . join ',', sort keys %{ $t->{open} }); $t->{open} = {}; return $ok->({}) }
    if ($method eq 'thread/backgroundTerminals/list') { return $ok->({ data => [map { { itemId => $_->{item}{id}, command => $_->{item}{command} } } grep { $_->{item}{type} eq 'commandExecution' } values %{ $t->{open} }], nextCursor => undef }) }
    if ($method eq 'thread/settings/update') {
        # One that answers late (codex-settings-late): a message sent at once goes before it tells what it took.
        return after(1.5, sub { $ok->({}); chosen($t, $params) }) if -e "$ENV{HOME}/codex-settings-late";
        $ok->({});
        return chosen($t, $params);
    }
    if ($method eq 'turn/start') {
        $t->{roots} = $params->{runtimeWorkspaceRoots} if $params->{runtimeWorkspaceRoots};
        chosen($t, $params) if $params->{collaborationMode};
        # Its Terminal takes back how it is resumed until the end of a turn that was told what it may do, and for as long
        # as that is everything.
        if ($params->{sandboxPolicy} && $t == $thread) { report('clear=1'); $t->{back} = $params->{sandboxPolicy}{type} ne 'dangerFullAccess' }
        # One it takes as the connection goes: nobody hears that it did.
        away() if $json->encode($params->{input}) =~ /lost on the way/;
        my $turn = begins($t, $params->{input}, $params->{clientUserMessageId});
        return if !$client->{sock}->opened;
        return $ok->({ turn => { id => $turn, status => 'inProgress' } });
    }
    if ($method eq 'turn/interrupt') {
        return $not->(-32600, 'no active turn to interrupt') if !$t->{turn};
        $ok->({});
        shown('interrupted') if $t == $thread;
        return ended($t, 'interrupted');
    }
    if ($method eq 'thread/compact/start') {
        $ok->({});
        $t->{turn} = { id => uuid(), status => 'inProgress', startedAt => time, began => ms() };
        push @{ $t->{turns} }, $t->{turn};
        note($t, 'thread/status/changed', status => activity($t));
        note($t, 'turn/started', turn => shown_turn($t->{turn}));
        my $item = started($t, { type => 'contextCompaction' });
        # Long enough to be seen at it on a busy computer.
        return after(0.6, sub { done($t, $item); ended($t, 'completed') });
    }
    $not->(-32601, "unknown method $method") if defined $id;
}
# In the test's home, with which it goes also where this one is killed.
sub short { "$ENV{HOME}/.stand-in-$$" }
sub opens {
    my $path = $socket;
    mkdir $_ for $home, "$home/app-server-control";
    # Codex keeps the socket where its path is short, and a link to it here.
    my $short = short();
    unlink $short, $path;
    if (open my $others, '<', "$ENV{HOME}/codex-server") {
        # Whoever joins is told the process that listens: one that has them, for as long as this one runs.
        chomp(my @theirs = <$others>);
        local $^F = 255;
        $listener = IO::Socket::UNIX->new(Local => $short) or die "no socket: $!";
        my $on = fileno $listener;
        pipe my $ready, my $tells or die "no pipe: $!";
        my ($to, $me) = (fileno $tells, $$);
        if (!(fork // die "no fork: $!")) { exec 'env', @theirs, $^X, '-e', "open my \$s, '+<&=$on'; listen \$s, 8; open my \$t, '>&=$to'; close \$t; 1 while getppid == $me && !select undef, undef, undef, 0.1" }
        close $tells;
        sysread $ready, my $none, 1;
    } else {
        $listener = IO::Socket::UNIX->new(Local => $short, Listen => 8) or die "no socket: $!";
    }
    symlink $short, $path or die "no link: $!";
}
sub away { close $_->{sock} for @clients; @clients = (); if ($listener) { close $listener; $listener = undef } unlink short(); shown('the server is away') }
END { unlink short() if $listener }

# The server alone. What it has said is on the disk, so that it is there when it is started again; a turn it
# did not end then was interrupted, as Codex's is. It ends with the test's home.
my $kept = "$home/stand-in-threads.json";
sub keep {
    my $restores = -e "$ENV{HOME}/codex-restores";
    my @all = map { { %$_, loaded => $restores ? $_->{loaded} : 0 } } grep { @{ $_->{turns} } } values %threads;
    open my $file, '>', "$kept.new" or return;
    print $file $json->encode(\@all);
    close $file;
    rename "$kept.new", $kept;
}
sub kept {
    open my $file, '<', $kept or return;
    local $/;
    for my $t (@{ $json->decode(<$file>) }) {
        if (my $turn = delete $t->{turn}) {
            # As Codex 0.178 keeps one its server's end cut: neither end nor length.
            @$_{qw(status completedAt durationMs)} = ('interrupted', undef, undef) for grep { $_->{id} eq $turn->{id} } @{ $t->{turns} };
        }
        $t->{open} = {};
        $count = $t->{n} if $t->{n} > $count;
        $threads{ $t->{id} } = $t;
    }
}
sub serve {
    if (-e "$ENV{HOME}/codex-old") { print STDERR "error: unrecognized subcommand 'daemon'\n\nUsage: codex app-server [OPTIONS]\n"; exit 2 }
    # One start at a time, as Codex's: of two chats that see their server gone, the second finds it there again.
    open my $lock, '>', "$ENV{HOME}/codex-server.lock" or die "no lock: $!";
    flock $lock, LOCK_EX;
    if ($daemon eq 'restart' && reached()) {
        my $until = Time::HiRes::time() + told('codex-forces', 60);
        if (rename "$ENV{HOME}/codex-turns", "$home/stand-in-say") { Time::HiRes::sleep(0.05) while -e "$home/stand-in-say" }
        my $runs = told('.codex/stand-in-server.pid', 0);
        Time::HiRes::sleep(told('codex-tells-late', 0));
        kill 'TERM', $runs;
        while (kill 0, $runs) {
            if (Time::HiRes::time() > $until) { logged('forced', $runs); kill 'KILL', $runs }
            Time::HiRes::sleep(0.02);
        }
    }
    if (reached()) { print $json->encode({ status => 'alreadyRunning', backend => 'pid', socketPath => $socket }), "\n"; exit 0 }
    if (-e "$ENV{HOME}/codex-down") { print STDERR "Error: the app server did not become ready\n"; exit 1 }
    # One whose server takes its time to come (codex-slow).
    Time::HiRes::sleep(3) if -e "$ENV{HOME}/codex-slow";
    print STDERR "WARNING: a stand-in\n";
    my $pid = fork // die "no fork: $!";
    if ($pid) {
        my $until = Time::HiRes::time() + 5;
        Time::HiRes::sleep(0.01) until reached() || Time::HiRes::time() > $until;
        print $json->encode({ status => "${daemon}ed", backend => 'pid', pid => $pid, socketPath => $socket }), "\n";
        exit 0;
    }
    POSIX::setsid();
    close $lock;
    open STDIN, '<', '/dev/null';
    open STDOUT, '>', '/dev/null';
    open STDERR, '>', '/dev/null';
    $SIG{TERM} = sub { $leaves = 1 };
    kept();
    opens();
    if (open my $file, '>', "$home/stand-in-server.new") { print $file $$; close $file; rename "$home/stand-in-server.new", "$home/stand-in-server.pid" }
}

# Its Terminal's side.
sub line {
    my ($line) = @_;
    if ($joins) {
        exit 0 if $line eq '/quit';
        if ($line =~ m{^/permissions (.+)}) { may($1); return shown('from now on') }
        # Taken back at the server it joined: told there in a moment.
        if ($line eq '/rewind' && open my $file, '>', "$home/stand-in-rewind") { print $file $ARGV[-1]; close $file; return shown('rewinding') }
        # Called something else there: the server tells its other clients in a moment.
        if ($line =~ m{^/rename (.+)} && open my $file, '>', "$home/stand-in-name") { my $name = $1; name({ id => $ARGV[-1] }, $name); print $file "$ARGV[-1]\n$name"; close $file; status('idle'); return shown('renamed') }
        # A new conversation, as /new begins one there: it begins at the
        # server with what is said next, and the Terminal is told of it.
        if ($line eq '/new') { report('clear=1'); $anew = uuid(); status('idle'); return shown('a new conversation') }
        if ($anew && open my $file, '>', "$home/stand-in-begin.new") {
            (my $new, $anew, $called) = ($anew, 0, $line);
            print $file getcwd() . "\n$new\n$line"; close $file; rename "$home/stand-in-begin.new", "$home/stand-in-begin";
            @ARGV = ('resume', $new);
            tells({ id => $new });
            # Its title has the name once the server has it, which writes it down in a moment.
            my $has;
            $has = sub { return after(0.02, $has) if !glob "$home/sessions/*/*/*/*-$new.jsonl"; titled(''); after(told('codex-names', 0.3), sub { name({ id => $new }, $line) }) };
            $has->();
            return shown("typed: $line");
        }
        # In the conversation it began there, or goes on with, said there.
        my $id = grep({ $_ eq 'resume' } @ARGV) ? $ARGV[-1] : '';
        if (open my $file, '>', "$home/stand-in-say.new") { print $file "$id\n$line"; close $file; rename "$home/stand-in-say.new", "$home/stand-in-say" }
        # What is said in it first is what one that it began is called.
        if (!$id && !defined $called) { $called = $line; titled('') }
        return shown("typed: $line");
    }
    if ($line =~ m{^/new}) { report('clear=1'); $thread = undef; $next = uuid(); status('idle'); return shown('a new conversation') }
    if ($line =~ m{^/open (\d+)}) { report('clear=1'); ($thread) = (grep { !$_->{parent} } sort { $a->{n} <=> $b->{n} } values %threads)[$1]; titled_anew(); tells($thread); status('idle'); return shown('opened') }
    if ($line eq '/rewind') { reverts($thread, 'thread/closed', 'thread/reverted'); return shown('reverted') }
    if ($line eq '/fork') {
        my $from = $thread;
        $next = uuid();
        titled_anew();
        $thread = begun(undef, called => $from->{called}, items => [@{ $from->{items} }], turns => [@{ $from->{turns} }]);
        name($thread, $from->{name});
        tells($thread);
        status('idle');
        return shown('forked');
    }
    if ($line =~ m{^/rename (.+)}) { renamed($thread, $1); status('idle'); return shown('renamed') }
    if ($line eq '/quit') { exit 0 }
    if ($line eq '/away') { return away() }
    if ($line eq '/back') { opens(); return shown('the server is back') }
    if ($line eq '/elsewhere') { $here = 0; $thread->{loaded} = 0 if $thread; return shown('not here') }
    if ($line eq '/old') { $old = 1; return shown('older') }
    if ($line =~ m{^/blocked (\w+)}) { status($1 eq 'on' ? 'blocked:kind=permission' : 'done'); return shown("blocked $1") }
    if ($line =~ m{^/mode (\w+) (\w+)}) { chosen($thread, { collaborationMode => { mode => $1, settings => { reasoning_effort => $2 } } }); return shown("mode $1") }
    if ($line eq '/ends') { my ($t) = grep { $_->{open}{'behind-1'} } values %threads; my $open = $t->{open}{'behind-1'}; done($t, { %{ $open->{item} }, status => 'completed', aggregatedOutput => "served\n", exitCode => 0, durationMs => 5000 }); return shown('it ended') }
    if ($line =~ m{^/many (\d+)}) {
        # A long conversation: turns of four items each.
        for my $n (1 .. $1) {
            my $turn = { id => uuid(), status => 'completed', startedAt => time, completedAt => time, durationMs => 1000 + $n, began => ms() };
            push @{ $thread->{turns} }, $turn;
            push @{ $thread->{items} }, map { { turnId => $turn->{id}, item => $_, startedAtMs => ms(), completedAtMs => ms() } } { type => 'userMessage', id => uuid(), content => [{ type => 'text', text => "message $n" }] }, (map { { type => 'commandExecution', id => uuid(), command => "step $n $_", commandActions => [], status => 'completed', aggregatedOutput => '', exitCode => 0 } } 1, 2), { type => 'agentMessage', id => uuid(), text => "answer $n" };
        }
        return shown('many');
    }
    if (!$thread) {
        # It is called as its first message at once, and written down so in a moment.
        my $t = $thread = begun(undef, called => $line);
        after(told('codex-names', 0.3), sub { name($t, $line) if !defined $t->{name} });
    }
    begins($thread, [{ type => 'text', text => $line }], uuid());
}
# The last turn taken back, and all that came in it.
sub reverts {
    my ($t, @told) = @_;
    my $turn = pop @{ $t->{turns} };
    @{ $t->{items} } = grep { $_->{turnId} ne $turn->{id} } @{ $t->{items} };
    note($t, $_) for @told;
}
# Another conversation in its Terminal, a moment after the command for it.
sub swaps {
    my ($line, $what, $then) = @_;
    # Refused, its words stay in the prompt.
    if ($thread && $thread->{turn} || unlink "$ENV{HOME}/codex-refuses") { $typed = $line; return shown("■ '/$what' is disabled while a task is in progress.") }
    logged('swaps', $line);
    $swaps = 1;
    my $shows = sub {
        ($swaps, $up) = (0, undef);
        print "\e[2J\e[H";
        titled_anew();
        titled('');
        tells($thread) if @{ $thread->{turns} };
        shown($_->{item}{type} eq 'userMessage' ? '› ' . join ' ', map { $_->{text} // '' } @{ $_->{item}{content} } : "• $_->{item}{text}") for grep { $_->{item}{type} =~ /^(userMessage|agentMessage)$/ } @{ $thread->{items} };
        shown("• Thread forked from " . ($thread->{called} // 'one') . " ($thread->{from})") if $thread->{from};
        status('idle');
        drawn();
        (my $keys, $input) = ($input, '');
        $taken = Time::HiRes::time() if $keys =~ /^[^\e]*[^\x00-\x1f\x7f]{3}/;
        keys_of($keys);
    };
    after(told('codex-swap', 0.06), sub {
        $then->();
        @{ $thread->{turns} } ? goal($thread) : note($thread, 'thread/started', thread => thread_of($thread));
        $swaps = 2;
        after(0.02, sub { report('clear=1') });
        after(0.04, $shows);
    });
}
sub typed_line {
    my ($line) = @_;
    if ($line =~ m{^/resume (\S+)$}) {
        my $id = $1;
        return shown("Already viewing $id") if $thread && $thread->{id} eq $id;
        return shown("No saved session found with ID $id.") if !$threads{$id} || !@{ $threads{$id}{turns} };
        return swaps($line, 'resume', sub { $thread = $threads{$id}; $thread->{loaded} = 1 });
    }
    if ($line eq '/clear') { return swaps($line, 'clear', sub { $next = uuid(); $thread = begun(undef) }) }
    # The first message of one names it.
    if ($thread && !@{ $thread->{turns} } && !defined $thread->{called} && $line !~ m{^/}) { my $t = $thread; $t->{called} = $line; titled(''); after(0.3, sub { name($t, $line) if !defined $t->{name} }) }
    return line($line);
}
sub keys_of {
    my ($keys) = @_;
    # What comes while it changes reaches neither.
    my $hears = -e "$ENV{HOME}/codex-hears";
    if ($swaps == 1 && !$hears) { return logged('lost', $json->encode([$keys])) }
    $input .= $keys;
    return if $swaps;
    while (length $input) {
        if ($pasting) {
            if ($input =~ s/^(.*?)\e\[201~//s) { $typed .= $1; $pasting = 0 } else { $typed .= $input; $input = '' }
            next;
        }
        if ($input =~ s/^\e\[200~//) { $pasting = 1; next }
        $input =~ s/^(.)//s;
        my $key = $1;
        if (%asks || $planned == 2 || $key eq "\e") { key($key); next }
        if ($key eq "\x03") {
            logged('ctrl-c', $typed eq '' ? 'quits' : $typed);
            exit 0 if $typed eq '';
            $typed = '';
        } elsif ($key eq "\r" && Time::HiRes::time() < $taken + 0.12) { $typed .= "\n" }
        elsif ($key eq "\r") {
            (my $line, $typed) = ($typed, '');
            typed_line($line) if $line =~ /\S/;
            return if $swaps && $hears;
            if ($swaps) { logged('lost', $json->encode([$input])) if length $input; $input = '' }
        } elsif ($key eq "\x7f") { chop $typed }
        else { $typed .= $key }
    }
    drawn() if !$swaps;
}
# The server closes one nobody is on any more, and what runs in it ends.
sub closes {
    my $most = told('codex-closes', 0) or return;
    for my $t (grep { $_->{loaded} && $_ != ($thread // 0) } values %threads) {
        if (grep { $_->{joined}{ $t->{id} } } @clients) { delete $t->{alone}; next }
        $t->{alone} //= Time::HiRes::time();
        next if Time::HiRes::time() < $t->{alone} + $most;
        logged('closed', $t->{id}, 'ended', sort keys %{ $t->{open} });
        ($t->{loaded}, $t->{open}) = (0, {});
        delete $t->{alone};
    }
}
sub key {
    my ($key) = @_;
    if ($planned == 2 && $key eq "\e") { $planned = 0; logged('esc', 'plan'); print "\e[2J\e[H"; return shown('the plan stays') }
    if (%asks && $typed eq '' && $key =~ /[y\e]/) {
        my ($id) = sort { $a <=> $b } keys %asks;
        return answered($id, { decision => $key eq 'y' ? 'accept' : 'cancel' }, 'Terminal');
    }
    if ($key eq "\e") { logged('esc'); return ended($thread, 'interrupted') if $thread; return }
    if ($key =~ /[\r\n]/) { (my $line, $typed) = ($typed, ''); return line($line) if $line ne ''; return }
    $typed .= $key;
}

if ($daemon) { serve() }
else {
    Time::HiRes::sleep(0.01) while -e "$ENV{HOME}/codex-waits";
    system 'stty', $draws ? 'raw' : '-icanon', '-echo', 'min', '1' if -t STDIN;
    opens() unless $alone || $joins;
}
$next = uuid();
shown('Stand-in Codex in a terminal');
# Codex keeps with a conversation what it may do, and a word it is opened with stands over that. `/permissions ask`, or
# `do all`, sets it here.
sub may { my ($how) = @_; if ($how) { open my $to, '>', "$home/stand-in-may" or die; print $to $how } open my $from, '<', "$home/stand-in-may" or return logged('may ask'); logged('may', <$from>) }
may(grep({ $_ eq '--yolo' } @ARGV) ? 'do all' : undef) if $joins;
if ($joins && grep { $_ eq 'resume' } @ARGV) { tells({ id => $ARGV[-1] }); shown("resumed $ARGV[-1]") }
# Codex's own program begins a conversation of its own as it starts, at the server it joined.
if ($joins && !grep({ $_ eq 'resume' } @ARGV) && open my $file, '>', "$home/stand-in-begin.new") { print $file getcwd(); close $file; rename "$home/stand-in-begin.new", "$home/stand-in-begin" }
status('idle');
while (1) {
    my $wait = @later ? $later[0][0] - Time::HiRes::time() : 60;
    if ($daemon) { exit 0 if !-d $home || $leaves && !grep { $_->{turn} } values %threads; $wait = $leaves ? 0.05 : 1 if $wait > ($leaves ? 0.05 : 1) }
    if ($draws && told('codex-closes', 0)) { closes(); $wait = 0.05 if $wait > 0.05 }
    my $select = IO::Select->new($daemon ? () : \*STDIN, $listener ? $listener : (), $returns ? $returns : (), map { $_->{sock} } @clients);
    for my $ready ($select->can_read($wait > 0 ? $wait : 0)) {
        if ($returns && $ready == $returns) { returned(); next }
        if ($ready == \*STDIN) {
            sysread(STDIN, my $keys, 4096) or exit 0;
            if ($draws) { keys_of($keys) } else { key($_) for split //, $keys }
        } elsif ($listener && $ready == $listener) {
            my $sock = $listener->accept or next;
            $sock->blocking(0);
            push @clients, { sock => $sock, raw => '', joined => {}, up => 0, since => 0 };
        } else {
            my ($client) = grep { $_->{sock} == $ready } @clients or next;
            my $n = sysread $ready, $client->{raw}, 1 << 20, length $client->{raw};
            if (!$n && !(!defined $n && $!{EAGAIN})) { close $ready; @clients = grep { $_ != $client } @clients; next }
            if (!$client->{spoken}) {
                next unless $client->{raw} =~ s/^(.*?\r\n\r\n)//s;
                my ($key) = $1 =~ /^Sec-WebSocket-Key: (\S+)/mi;
                logged('joins') if told('codex-hello-late', 0);
                late('codex-hello-late', sub {
                    print {$ready} "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: " . encode_base64(Digest::SHA::sha1("${key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11"), '') . "\r\n\r\n";
                    $ready->flush;
                });
                $client->{spoken} = 1;
            }
            while (length $client->{raw} >= 2) {
                my ($kind, $n) = unpack 'CC', $client->{raw};
                my $at = 2;
                $n &= 0x7f;
                if ($n == 126) { last if length $client->{raw} < 4; $n = unpack 'n', substr $client->{raw}, 2, 2; $at = 4 }
                elsif ($n == 127) { last if length $client->{raw} < 10; (undef, $n) = unpack 'NN', substr $client->{raw}, 2, 8; $at = 10 }
                last if length $client->{raw} < $at + 4 + $n;
                my $mask = substr $client->{raw}, $at, 4;
                my $body = substr $client->{raw}, $at + 4, $n;
                substr $client->{raw}, 0, $at + 4 + $n, '';
                $body ^= substr $mask x (int($n / 4) + 1), 0, $n;
                hear($client, $json->decode($body)) if ($kind & 15) == 1;
                last unless grep { $_ == $client } @clients;
            }
        }
    }
    while (@later && $later[0][0] <= Time::HiRes::time()) { (shift @later)->[1]->() }
    keep() if $daemon;
    # As Codex 0.178 tells the other clients of one taken back in a Terminal.
    if ($daemon && open my $file, '<', "$home/stand-in-rewind") {
        chomp(my $id = <$file> // '');
        close $file;
        unlink "$home/stand-in-rewind";
        reverts($threads{$id}, 'thread/reverted') if $threads{$id};
    }
    if ($daemon && open my $file, '<', "$home/stand-in-name") {
        chomp(my ($id, $name) = <$file>);
        close $file;
        unlink "$home/stand-in-name";
        if (my $t = $threads{$id}) { $t->{name} = $t->{called} = $name; note($t, 'thread/name/updated', threadName => $name) }
    }
    # Taken away before it is read: the next may come in its place meanwhile.
    if ($daemon && rename("$home/stand-in-begin", "$home/stand-in-begun") && open my $file, '<', "$home/stand-in-begun") {
        chomp(my ($cwd, $id, $said) = <$file>);
        close $file;
        $next = $id || uuid();
        my $says = defined $said && $said ne '';
        $there = begun(undef, cwd => $cwd // '', unsaid => !$says);
        note($there, 'thread/started', thread => thread_of($there));
        begins($there, [{ type => 'text', text => $said }], undef) if $says;
    }
    if ($daemon && open my $file, '<', "$home/stand-in-say") {
        chomp(my ($id, $line) = <$file>);
        close $file;
        unlink "$home/stand-in-say";
        my $t = $id ? $threads{$id} : $there;
        begins($t, [{ type => 'text', text => $line }], undef) if $t;
        after(0.3, sub { name($t, $line) if !defined $t->{name} }) if $t && !$id;
    }
}
