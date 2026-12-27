#!/usr/bin/perl
# A stand-in for Pi's own program in a Terminal, as `pi` typed into a shell: it tells how its
# conversation is resumed (OSC 7577, `pi [--agent-dir DIR] --session ID`, and those of its own words that say what
# it may load and use) and when it works (OSC 7501), draws its
# prompt between two rules across the screen, takes a paste in brackets and Return, and writes
# each message and answer to its file of the conversation as Pi does (docs/session-format.md):
# rows that each name the one before, so that it goes back within one file.
# Begun, it tells of its conversation at once, for the tests to need no first message; one begun
# with /new it tells of as Pi does, with the first message, and takes back what it told before.
# Where Moonship's extension is in its folder as it begins, or as /reload is typed, it speaks what
# that one does (extensions/pi-v2.js). `pi-will` in the home says what it does of what is asked
# over that line: `cancel`, `deaf` (nothing, and no answer), `gone` (the line ends), `slow`.
# `pi-holds` says for how many seconds that extension holds a message that begins a turn, until the files
# are kept, or `stays` for as long as that file is there; and that Pi works meanwhile (an answer goes on while `pi-goes-on` is there): with `pi-older` the first one, which told nobody; `pi-runs` tells what it held, and into which turn each message went.
use strict;
use warnings;
use Cwd qw(getcwd);
use Fcntl qw(O_WRONLY O_CREAT O_EXCL);
use FindBin qw($RealBin);
use IO::Select;
use IO::Socket::UNIX;
use JSON::PP;
use MIME::Base64 qw(encode_base64);
use POSIX ();
use Time::HiRes qw(time);
$| = 1;
$SIG{PIPE} = 'IGNORE';
my $json = JSON::PP->new->canonical->utf8;
my @models = (
    { provider => 'stand', id => 'neon', name => 'Neon', reasoning => JSON::PP::true, input => ['text', 'image'], contextWindow => 200000 },
    { provider => 'stand', id => 'argon', name => 'Argon', reasoning => JSON::PP::false, input => ['text'], contextWindow => 100000 },
);
if ("@ARGV" =~ /--mode rpc/) {
    # As a chat's own it is the other stand-in, where a test put that beside it.
    exec "$RealBin/pi-rpc", @ARGV if -x "$RealBin/pi-rpc";
    while (my $in = <STDIN>) {
        my $asked = $json->decode($in);
        print $json->encode({ type => 'response', command => $asked->{type}, success => JSON::PP::true, data => { models => \@models } }), "\n";
    }
    exit;
}
# Pi names its process anew: the system tells its environment from then on, and none of its arguments. So this
# begins once more under that name, with those in a variable ($0 would take the environment away as well).
if (my $begun = delete $ENV{PI_BEGUN}) {
    @ARGV = @{ $json->decode($begun) };
} else {
    $ENV{PI_BEGUN} = $json->encode(\@ARGV);
    exec { $^X } 'pi', $0;
}
my $home = $ENV{HOME};
my $id = '0197a4c2-5b1e-7c3d-8e4f-a0b1c2d3e4f6';
for my $at (0 .. $#ARGV - 1) {
    $id = $ARGV[$at + 1] if $ARGV[$at] eq '--session' || $ARGV[$at] eq '--session-id';
}
my $folder = getcwd();
(my $safe = $folder) =~ s{^/}{};
$safe =~ s{[/\\:]}{-}g;
my $own = $ENV{PI_CODING_AGENT_DIR} // "$home/.pi/agent";
@ARGV > 1 && $ARGV[0] eq '--agent-dir' and $own = $ARGV[1];
my $dir = "$own/sessions/--$safe--";
system('mkdir', '-p', $dir);
# One that is there it goes on with, whoever began it: Pi finds it by its id.
opendir my $all, $dir or die "$dir: $!";
my ($begun) = grep { /_\Q$id\E\.jsonl\z/ } readdir $all;
my $file = "$dir/" . ($begun // "2026-12-19T09-00-00-000Z_$id.jsonl");
# `--fork FILE`: it begins as a copy of the conversation in that, with a file of its own here.
for my $at (grep { $ARGV[$_] eq '--fork' } 0 .. $#ARGV - 1) {
    if (-e "$home/pi-no-fork") { print "Error: Cannot fork: this Pi copies nothing\r\n"; exit 1 }
    open my $from, '<', $ARGV[$at + 1] or die "Error: Cannot fork: $ARGV[$at + 1]: $!";
    my (undef, @copied) = <$from>;
    open my $to, '>', $file or die "$file: $!";
    print $to $json->encode({ type => 'session', version => 3, id => $id, timestamp => '2026-12-19T09:00:00.000Z', cwd => $folder, parentSession => $ARGV[$at + 1] }), "\n", @copied;
    close $to;
}
sub noted { my ($name, $text) = @_; open my $out, '>>', "$home/$name" or die; print $out "$text\n"; close $out }

# The conversation: its rows, each by its id, and the one it ends at. No two of any have one id.
my (@rows, %row, $leaf, $there);
my $named = 0;
sub head { return { type => 'session', version => 3, id => $id, timestamp => '2026-12-19T09:00:00.000Z', cwd => $folder } }
sub entry {
    my ($entry) = @_;
    my $added = { id => sprintf('t%07d', ++$named), parentId => $leaf, timestamp => '2026-12-19T09:00:01.000Z', %$entry };
    push @rows, $added;
    $row{ $leaf = $added->{id} } = $added;
    # Nothing is there before something is said.
    my @new = $there ? ($added) : $entry->{type} eq 'message' || $entry->{type} eq 'session_info' ? (head(), @rows) : return;
    sysopen my $out, $file, O_WRONLY | ($there ? 0 : O_CREAT | O_EXCL) or die "$file: $!";
    seek $out, 0, 2;
    print $out map { $json->encode($_) . "\n" } @new;
    close $out;
    $there = 1;
}
sub path { my @path; for (my $at = $leaf; defined $at; $at = $row{$at}{parentId}) { unshift @path, $row{$at} } return @path }
sub written { my ($row) = @_; return $row && $row->{type} eq 'message' && $row->{message}{role} eq 'user' }

# Its words as it began, and those it is resumed with, too: its RESUME_FLAGS (args.js).
if (open my $log, '>>', "$home/pi-words") { print $log "@ARGV\n"; close $log }
my @kept;
for (my $at = 0; $at < @ARGV; $at++) {
    if ($ARGV[$at] =~ /^(--tools|-t|--exclude-tools|-xt|--extension|-e|--skill|--append-system-prompt)$/) { push @kept, @ARGV[$at, $at + 1]; $at++ }
    elsif ($ARGV[$at] =~ /^(--no-tools|-nt|--no-builtin-tools|-nbt|--no-extensions|-ne|--no-skills|-ns|--approve|-a|--no-approve|-na)$/) { push @kept, $ARGV[$at] }
}

sub b64 { return encode_base64($_[0], '') }
# Tells the Terminal how its conversation is resumed, when it may; or that there is none.
sub report {
    my ($clear) = @_;
    return unless defined $ENV{OSC7577_TOKEN};
    require Digest::SHA;
    my $body = "pid=$$:time=" . int(time) . ($clear ? ':clear=1' : ':argv=' . join(',', map { b64($_) } 'pi', ($own eq "$home/.pi/agent" ? () : ('--agent-dir', $own)), '--session', $id, @kept) . ':cwd=' . b64($folder));
    print "\e]7577;$body:mac=" . Digest::SHA::sha256_hex("$body:$ENV{OSC7577_TOKEN}") . "\e\\";
}
sub status { my ($state, $said) = @_; print "\e]7501;state=$state:app=pi" . (defined $said ? ':msg=' . b64($said) : '') . "\e\\" }

# A frame goes out as Pi's do (pi-tui's `doRender`): in one piece, between the marks that tell a terminal when it is
# whole (mode 2026). `pi-draws` says for how many seconds it stops in the middle of each.
my ($editor, $last, $list) = ('', '', 0);
sub draw {
    my ($begins, $rest) = ("\e[?2026h\e[H\e[2J pi stand-in\r\n", $last ne '' ? " $last\r\n" : '');
    if ($list) {
        $rest .= " Which model?\r\n > neon\r\n   argon\r\n";
    } else {
        my $rule = '─' x 60;
        (my $shown = $editor) =~ s/\n/\r\n /g;
        $rest .= "$rule\r\n $shown\r\n$rule\r\n";
    }
    if (open my $in, '<', "$home/pi-draws") { print $begins; $begins = ''; select undef, undef, undef, <$in> }
    print "$begins$rest\e[?2026l";
}
sub shown { $last = $_[0]; draw() }

# Whether the files before the turn of conversation $id that began at $since are kept by now, as the Core's program
# keeps them in a repository: what it says of the conversation tells of work since then. A real agent has an answer to
# wait for before it changes a file; a stand-in waits for this, however busy the computer is, for 8 seconds at most.
sub files_kept {
    my ($top, $id, $since) = @_;
    1 while !-e "$top/.git" && $top =~ s{/[^/]*$}{};
    return 1 if !-e "$top/.git" || Time::HiRes::time() * 1000 > $since + 8000;
    my ($said) = glob('"' . ($ENV{XDG_STATE_HOME} // "$ENV{HOME}/.local/state") . "/moonship/chats/files\"/*-$id.json");
    open my $file, '<', $said // '' or return 0;
    return grep { $_ >= $since } map { /"from":([\d.]+)/g } <$file>;
}

# What it does now, until when: a message answered (until Esc, where it begins with "wait"), or a
# summary; and the messages that wait for its next step.
my ($model, $level) = ($models[0], 'medium');
my ($does, $until, $answers, $about, @steered) = ('', 0, '');
my ($loaded, $runs, $busy, @held, @typed) = (0, 0, 0);
# Since when it works on a message: it says so of one that it holds, too.
my $works = 0;
sub since { my $at = int(($works || time) * 1000); $works = 0; return $at }
sub answered { my ($text, $why) = @_; entry({ type => 'message', message => { role => 'assistant', content => [{ type => 'text', text => $text }], stopReason => $why, provider => $model->{provider}, model => $model->{id}, usage => { input => 1000, output => 200, cacheRead => 0, cacheWrite => 0, cost => { total => 0.25 } } } }) }
sub words { my ($content) = @_; return (split /\n/, join '', map { $_->{text} // '' } @$content)[0] // '' }
sub begins {
    my ($content, $goes) = @_;
    my $text = join '', map { $_->{text} // '' } @$content;
    $runs++ if !$goes;
    noted('pi-runs', "$runs " . words($content));
    return writes($text, $1, $2) if $text =~ /^writes (\S+) (.+)$/;
    return checks($text, $1, $2) if $text =~ /^checks (\d+) (.+)$/;
    since();
    entry({ type => 'message', message => { role => 'user', content => $content } });
    report() if @{ [grep { written($_) } @rows] } == 1;
    ($does, $answers) = ('answers', join '', map { $_->{text} // '' } @$content);
    $until = $answers =~ /^wait/ ? 9e99 : time + ($answers =~ /slowly/ ? 1.5 : -e "$home/pi-quick" ? 0.002 : 0.2);
    status('working');
}
# A turn that writes a file of its folder, at the times it does; while `holds` is in its home it goes on.
sub writes {
    my ($text, $path, $words) = @_;
    my $since = since();
    my $now = sub { my $t = time; POSIX::strftime('%Y-%m-%dT%H:%M:%S', gmtime $t) . sprintf '.%03dZ', ($t - int $t) * 1000 };
    status('working');
    entry({ type => 'message', timestamp => $now->(), message => { role => 'user', content => [{ type => 'text', text => $text }] } });
    report() if @{ [grep { written($_) } @rows] } == 1;
    select(undef, undef, undef, 0.4);
    select(undef, undef, undef, 0.05) until files_kept($folder, $id, $since);
    { open my $to, '>', $path or die "$path: $!"; print $to "$words\n" }
    select(undef, undef, undef, 0.1);
    select(undef, undef, undef, 0.05) while -e "$home/holds";
    $last = "wrote $words";
    entry({ type => 'message', timestamp => $now->(), message => { role => 'assistant', content => [{ type => 'text', text => $last }], stopReason => 'stop', provider => $model->{provider}, model => $model->{id} } });
    status('done');
    tells();
}
# A command it does not run: it printed what `printed` in its home holds, and while `changes` is there a file of its
# folder changes after it.
sub printed { open my $from, '<', "$home/printed" or return "done\n"; local $/; return scalar <$from> }
sub changed { return unless -e "$home/changes"; select(undef, undef, undef, 0.05); open my $to, '>', "$folder/later.txt" or die "later.txt: $!"; print $to time, "\n"; close $to }
sub checks {
    my ($text, $exit, $command) = @_;
    my $since = since();
    my $now = sub { my $t = time; POSIX::strftime('%Y-%m-%dT%H:%M:%S', gmtime $t) . sprintf '.%03dZ', ($t - int $t) * 1000 };
    my $says = sub { entry({ type => 'message', timestamp => $now->(), message => { @_ } }) };
    my @by = (provider => $model->{provider}, model => $model->{id});
    status('working');
    $says->(role => 'user', content => [{ type => 'text', text => $text }]);
    report() if @{ [grep { written($_) } @rows] } == 1;
    select(undef, undef, undef, 0.4);
    select(undef, undef, undef, 0.05) until files_kept($folder, $id, $since);
    my $call = "call_$named";
    $says->(role => 'assistant', content => [{ type => 'toolCall', id => $call, name => 'bash', arguments => { command => $command } }], stopReason => 'toolUse', @by);
    my $printed = printed();
    $says->(role => 'toolResult', toolCallId => $call, toolName => 'bash', content => [{ type => 'text', text => $exit ? "$printed\n\nCommand exited with code $exit" : $printed }], isError => $exit ? JSON::PP::true : JSON::PP::false);
    changed();
    select(undef, undef, undef, 0.1);
    $last = "ran $command";
    $says->(role => 'assistant', content => [{ type => 'text', text => $last }], stopReason => 'stop', @by);
    status('done');
    tells();
}
# A message goes into the turn that goes on, or waits for the end of the summary. A quiet Pi takes it, and the
# extension holds it until the files are kept, one at a time: Pi would refuse the next as the turn of the first
# has begun by then (agent-session.js), so the extension gives those that came meanwhile into that. $then is
# done once it went in.
sub message {
    my ($content, $then, $typed) = @_;
    my $for = 0;
    if ($loaded && open my $in, '<', "$home/pi-holds") { $for = <$in> }
    my $stays = $for eq 'stays';
    $for = 9**9 if $stays;
    if (!$does && ($for > 0 || @held)) {
        noted('pi-runs', 'holds ' . words($content));
        if (!-e "$home/pi-older") { $works ||= time; status('working') }
        elsif (!(my $pid = fork // die)) {
            open STDIN, '<', '/dev/null'; open STDOUT, '>', '/dev/null'; open STDERR, '>&', \*STDOUT;
            exec '/bin/sh', '-c', "sleep $for; :", 'moonship', 'chat', 'keep', 'pi', $id;
        }
        return push @held, { content => $content, then => $then, typed => $typed, until => time + $for, stays => $stays };
    }
    $does ? push @steered, $content : begins($content);
    $then->() if $then;
}
sub lets_go {
    my ($first, @others) = splice @held;
    begins($first->{content});
    push @steered, map { $_->{content} } @others;
    for (grep { $_ } map { $_->{then} } $first, @others) { $_->() }
    # Its main loop waits for the end of the turn that a line typed there began. Free again it goes on with
    # those typed meanwhile, which go into the turn too.
    push @steered, splice @typed if !$first->{typed};
    $busy = $first->{typed};
}
# Return in its prompt: into the turn or behind the summary; else its main loop takes one at a time, and what is
# typed until that one's turn is over is the next.
sub enters {
    my ($content) = @_;
    return push @steered, $content if $does;
    return push @typed, $content if $busy;
    $busy = 1;
    message($content, undef, 1);
}
sub compacts {
    ($about) = @_;
    my $users = grep { written($_) } path();
    return 'Nothing to compact (session too small)' if $users < 2;
    ($does, $until) = ('compacts', time + ($about =~ /slowly/ ? 1.5 : 0.3));
    status('working', 'Compacting context');
    return;
}
sub ends {
    my $goes = $does eq 'answers';
    if ($does eq 'compacts') {
        $does = '';
        if ($about =~ /fail/) {
            status('error', 'the model is away');
        } else {
            entry({ type => 'compaction', summary => "Summed up. $about", firstKeptEntryId => $leaf, tokensBefore => 900 });
            status('done');
        }
    } else {
        answered("You said: $answers", 'stop');
        $last = "You said: $answers";
        $does = '';
        status('done') unless @steered;
    }
    tells();
    if (@steered) { $goes ? begins(shift @steered, 1) : message(shift @steered) }
    draw();
}

# Moonship's extension.
my ($why, $line, $heard, $goes) = ('startup');
sub load {
    ($why) = @_;
    # One of another's by that name is not it.
    my ($in, $first);
    $first = <$in> if open($in, '<', "$own/extensions/moonship.js");
    $loaded = ($first // '') =~ /moonship skill setup/ && !-e "$home/pi-keeps-out" && ($ENV{MOONSHIP_TERMINAL} // '') =~ /^\d+$/;
    comes();
}
sub say { my ($what) = @_; syswrite $line, $json->encode($what) . "\n" if $line }
# As Pi counts: the tokens and the cost of every answer there is, the context of the way it goes on
# with, which is unknown after a summary until the next answer.
sub state {
    my @used = map { $_->{message}{usage} // () } grep { $_->{type} eq 'message' } @rows;
    my %tokens = map { my $kind = $_; my $sum = 0; $sum += $_->{$kind} for @used; ($kind => $sum) } qw(input output cacheRead cacheWrite);
    my $fills = 0;
    for (path()) { $fills = $_->{type} eq 'compaction' ? undef : $_->{type} eq 'message' && $_->{message}{usage} ? ($fills // 0) + 1200 : $fills }
    return { end => $leaf, rows => scalar @rows, model => $model, thinkingLevel => $level, contextUsage => { tokens => $fills, contextWindow => $model->{contextWindow}, percent => undef }, tokens => \%tokens, cost => 0.25 * @used };
}
sub tells { say({ state => state() }) }
sub will { open my $in, '<', "$home/pi-will" or return ''; return <$in> // '' }
sub comes {
    return if !$loaded || $line;
    $line = IO::Socket::UNIX->new(Peer => "$ENV{MOONSHIP_RUNTIME_DIR}/pi/$ENV{MOONSHIP_TERMINAL}.sock") or return;
    $heard = '';
    say({ hello => 1, session => $id, file => $file, reason => $why, state => state() });
}
sub hears {
    my $n = sysread $line, my $piece, 65536;
    return undef $line if !$n;
    $heard .= $piece;
    while ($line && $heard =~ s/^(.*)\n//) {
        my $ask = $json->decode($1);
        if ($ask->{go}) { $goes = 1; next }
        noted('pi-asked', "$ask->{do}" . join '', map { defined $ask->{$_} ? " $ask->{$_}" : '' } qw(provider model level about text));
        my $will = will();
        next if $will =~ /deaf/ && $ask->{do} ne 'models';
        return undef $line if $will =~ /gone/ && $ask->{do} ne 'models';
        select undef, undef, undef, 0.6 if $will =~ /slow/ && $ask->{do} ne 'models';
        my ($done, $error) = $will =~ /cancel/ && $ask->{do} =~ /back|undo|new|model$|thinking/ ? (undef, 'cancelled') : acts($ask);
        # One that began anew answered nobody: its line is the next one's. A message is answered as it goes in.
        next if $ask->{do} =~ /^(new|send)$/ && !defined $error;
        say({ n => $ask->{n}, defined $error ? (error => $error) : (ok => $done) });
        tells();
    }
}
sub acts {
    my ($ask) = @_;
    my $do = $ask->{do};
    return (undef, 'late') if time * 1000 >= $ask->{until};
    return { models => \@models } if $do eq 'models';
    return (undef, 'compacting') if $do eq 'send' && $does eq 'compacts';
    if ($do eq 'send') {
        my @pictures = map { my ($path, $type) = ($_->{path}, $_->{type}); open my $in, '<:raw', $path or return (undef, "$path: $!"); local $/; { type => 'image', data => b64(<$in>), mimeType => $type } } @{ $ask->{pictures} };
        # Pi says behind the words what became of a picture's size.
        message([{ type => 'text', text => $ask->{text} . "\n\n[Image: original 4000x3000, displayed at 2000x1500.]" }, @pictures], sub { say({ n => $ask->{n}, ok => undef }); tells() });
        return draw();
    }
    return (undef, 'working') if $does || @held;
    if ($do eq 'model') {
        return (undef, 'no such model') unless chooses("$ask->{provider}/$ask->{model}");
    } elsif ($do eq 'thinking') {
        thinks($ask->{level});
    } elsif ($do eq 'compact') {
        my $not = compacts($ask->{about});
        return defined $not ? (undef, $not) : undef;
    } elsif ($do eq 'back' || $do eq 'undo') {
        my $to = $ask->{message};
        if ($do eq 'undo') {
            undef $to;
            for (reverse path()) {
                last if $_->{type} eq 'message';
                next if $_->{type} ne 'custom';
                $to = $_->{data}{from} if $_->{data}{did} eq 'back';
                last;
            }
        } elsif (!grep { $_->{id} eq $to } path()) {
            undef $to;
        }
        return (undef, 'not there') if !defined $to;
        entry({ type => 'custom', customType => 'moonship', data => { did => 'stands' } }) if $do eq 'back' && written($row{$leaf});
        my $from = $leaf;
        $leaf = $do eq 'back' ? $row{$to}{parentId} : $to;
        entry({ type => 'custom', customType => 'moonship', data => { did => $do, from => $from, to => $to } });
        shown($do eq 'back' ? 'gone back' : 'back again');
    } elsif ($do eq 'new') {
        anew('new');
        return;
    } else {
        return (undef, 'unknown');
    }
    return state();
}
sub chooses {
    my ($name) = @_;
    my ($chosen) = grep { "$_->{provider}/$_->{id}" eq $name } @models or return 0;
    $model = $chosen;
    entry({ type => 'model_change', provider => $model->{provider}, modelId => $model->{id} });
    return 1;
}
sub thinks {
    my ($to) = @_;
    return if $to eq $level;
    $level = $to;
    entry({ type => 'thinking_level_change', thinkingLevel => $level });
}

# Another conversation: a run that goes on ends, what was told of this one is taken back, and the
# next is told of with its first message.
sub anew {
    my ($reason) = @_;
    # What the extension holds stays in this one: its turn begins first.
    lets_go() if @held;
    answered('', 'aborted') if $does eq 'answers';
    ($does, $busy, @steered) = ('', 0);
    @typed = ();
    my $next = sprintf('0197a4c2-5b1e-7c3d-8e4f-%012x', $$ * 1000 + int(time) % 1000);
    my $into = "$dir/2026-12-19T09-10-00-000Z_$next.jsonl";
    if ($line) {
        say({ leaves => $reason, file => $into });
        ($goes, my $most) = (0, time + 0.3);
        while ($line && !$goes && time < $most) { hears() if IO::Select->new($line)->can_read(0.02) }
        undef $line;
    }
    report('clear');
    ($id, $file, $leaf, $there) = ($next, $into);
    (@rows, %row) = ();
    entry({ type => 'model_change', provider => $model->{provider}, modelId => $model->{id} });
    status('idle');
    load($reason);
    shown('a new conversation');
}

sub entered {
    my ($text) = @_;
    # As Pi's prompt: all of a trimmed text that begins with ! is one
    # command (interactive-mode.js). Told where it ran, not run, but for a sleep.
    (my $trimmed = $text) =~ s/^\s+|\s+$//g;
    noted('pi-typed', $trimmed =~ s/\n/\\n/gr);
    if ($trimmed =~ m{^/(new|compact|model|thinking|name|reload|tree|stop)(?: +(.*))?$}s) {
        my ($command, $rest) = ($1, $2 // '');
        return anew('new') if $command eq 'new';
        # As Ctrl+Z in Pi: the shell has the Terminal until `fg`.
        if ($command eq 'stop') {
            print "\e[?2004l";
            system('stty', 'sane');
            kill 'TSTP', 0;
            system('stty', 'raw', '-echo');
            print "\e[?2004h";
            return shown('back in front');
        }
        return entry({ type => 'session_info', name => $rest }) if $command eq 'name';
        return shown("Wait for the current response to finish before $command.") if $does;
        if ($command eq 'compact') {
            my $not = compacts($rest);
            status('error', $not) if defined $not;
        } elsif ($command eq 'model') {
            $list = !chooses($rest);
        } elsif ($command eq 'thinking') {
            thinks($rest);
        } elsif ($command eq 'tree') {
            # To the answer to `rest`, as chosen in its list: written down
            # nowhere before something follows.
            ($leaf) = map { $_->{id} } grep { $_->{type} eq 'message' && $_->{message}{content}[0]{text} eq "You said: $rest" } @rows;
        } else {
            undef $line;
            load('reload');
        }
        tells();
        return shown("did $command");
    }
    if ($trimmed =~ /^!!?(.*)$/s) {
        (my $command = $1) =~ s/^\s+|\s+$//g;
        if ($command ne '') {
            noted('pi-ran', $command);
            # As the real one: in a shell with a session of its own, which its input is not for; it says nothing of it.
            if ($command =~ /^sleep /) { require POSIX; my $pid = fork // die; if (!$pid) { POSIX::setsid(); open STDIN, '<', '/dev/null'; open STDOUT, '>', '/dev/null'; open STDERR, '>&', \*STDOUT; exec '/bin/bash', '-c', "$command; :" } }
            return draw();
        }
    }
    # Told `ask`, it asks something, as an extension's confirm does,
    # until the next line.
    if ($text eq 'ask') {
        status('blocked');
        return shown('Allow it?');
    }
    enters([{ type => 'text', text => $text }]);
    draw();
}

if (open my $in, '<', $file) {
    <$in>;
    @rows = map { $json->decode($_) } <$in>;
    %row = map { $_->{id} => $_ } @rows;
    ($leaf, $there, $named) = ($rows[-1]{id}, 1, scalar @rows);
} else {
    entry({ type => 'session_info', name => '' });
}
system('stty', 'raw', '-echo');
print "\e[?2004h";
report();
draw();
load('startup');
my ($pasting, $in) = (0, '');
while (1) {
    my $on = $does eq 'answers' && -e "$home/pi-goes-on";
    my $wait = $on ? 0.05 : $does ? $until - time : 1;
    $wait = $held[0]{until} - time if @held && $held[0]{until} - time < $wait;
    $wait = 0.05 if @held && $held[0]{stays} && $wait > 0.05;
    $wait = 0 if $wait < 0;
    my $most = $loaded && !$line ? 0.05 : 1;
    $wait = $most if $wait > $most;
    my @ready = IO::Select->new(\*STDIN, $line // ())->can_read($wait);
    comes();
    ends() if $does && !$on && time >= $until;
    lets_go() if @held && ($held[0]{stays} ? !-e "$home/pi-holds" : time >= $held[0]{until});
    if ($busy && !$does && !@held) { $busy = 0; enters(shift @typed) if @typed }
    for my $from (@ready) {
        if ($line && $from == $line) { hears(); next }
        next if $from != \*STDIN;
        sysread(STDIN, my $typed, 4096) or exit;
        for my $byte (split //, $typed) {
            $in .= $byte;
            if ($in =~ /\e\[200~$/) { $pasting = 1; $in = ''; next }
            if ($in =~ /^(.*)\e\[201~$/s) { $editor .= $1; $pasting = 0; $in = ''; next }
            next if $pasting || $in =~ /^\e\[/ && length($in) < 6;
            if ($in eq "\r") {
                $in = '';
                my $text = $editor;
                $editor = '';
                entered($text) if $text ne '' && !$list;
                next;
            }
            next if $in eq "\e";
            $editor .= $in if $in !~ /^\e/;
            $in = '';
        }
        # One Esc alone stops it, or closes the list.
        if ($in eq "\e") {
            $in = '';
            $list = 0;
            if ($does eq 'answers') {
                answered('', 'aborted');
                ($does, $last) = ('', 'stopped');
                status('idle');
                tells();
                begins(shift @steered) if @steered;
            }
        }
        draw();
    }
}
