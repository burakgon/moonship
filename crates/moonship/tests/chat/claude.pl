#!/usr/bin/perl
# A stand-in for `claude -p --input-format stream-json --output-format stream-json`: it speaks what
# probe/rec recorded of Claude Code 2.1.348, and does what the first word of each message asks.
# It logs its arguments, mark, answers and control requests to $HOME/claude.log.
use strict;
use warnings;
use Cwd ();
use JSON::PP;
use MIME::Base64 ();
use Time::HiRes ();
use utf8;
$| = 1;
my $json = JSON::PP->new->canonical->utf8;
my ($session, $resume) = ('', 0);
# The mode it is in, as Claude Code tells it: its settings', its start flag's, then each it is set to.
our $mode = 'default';
if (open my $own, '<', ($ENV{CLAUDE_CONFIG_DIR} // "$ENV{HOME}/.claude") . '/settings.json') { local $/; $mode = $1 if (<$own> // '') =~ /"defaultMode"\s*:\s*"(\w+)"/ }
# The conversation it is a copy of, under an id of its own, until something is said in that.
my $copies;
if ((grep { $_ eq '--fork-session' } @ARGV) && (grep { $_ eq '--session-id' } @ARGV)) {
    for my $i (reverse 0 .. $#ARGV) { ($copies) = (splice @ARGV, $i, 2)[1] if $ARGV[$i] eq '--resume' }
}
for my $i (0 .. $#ARGV) {
    $session = $ARGV[$i + 1] if $ARGV[$i] eq '--session-id';
    ($session, $resume) = ($ARGV[$i + 1], 1) if $ARGV[$i] eq '--resume';
    $mode = $ARGV[$i + 1] if $ARGV[$i] eq '--permission-mode';
    $mode = 'bypassPermissions' if $ARGV[$i] eq '--dangerously-skip-permissions';
}
my $home = $ENV{CLAUDE_CONFIG_DIR} // "$ENV{HOME}/.claude";
# `own-folders` in its home: it keeps a conversation as Claude Code does, in a
# folder named for the one it is had in, which its records name.
my %there = -e "$ENV{HOME}/own-folders" ? (cwd => Cwd::getcwd()) : ();
my $place = "$home/projects/" . (%there ? $there{cwd} =~ s/[^A-Za-z0-9]/-/gr : 'stand-in');
my $file = "$place/$session.jsonl";
# Whether the files before the turn of conversation $id that began at $since are kept by now, as the Core's program
# keeps them in a repository: what it says of the conversation tells of work since then. A real agent has an answer to
# wait for before it changes a file; a stand-in waits for this, however busy the computer is, for 8 seconds at most.
# Of a project with several repositories, for those of each: `repositories` in its home says how many it has.
sub files_kept {
    my ($top, $id, $since) = @_;
    1 while !-e "$top/.git" && $top =~ s{/[^/]*$}{};
    my ($several, $many) = 0;
    $several = <$many> if open $many, '<', "$ENV{HOME}/repositories";
    return 1 if !$several && !-e "$top/.git" || Time::HiRes::time() * 1000 > $since + 8000;
    my ($said) = glob('"' . ($ENV{XDG_STATE_HOME} // "$ENV{HOME}/.local/state") . "/moonship/chats/files\"/*-$id.json");
    open my $file, '<', $said // '' or return 0;
    return ($several || 1) <= grep { $_ >= $since } map { /"from":([\d.]+)/g } <$file>;
}
# A message `checks EXIT LINE` has a stand-in tell of a command it does not run: it printed what `printed` in its
# home holds, and while `changes` is there a file of its folder changes after it.
sub printed { open my $from, '<', "$ENV{HOME}/printed" or return "done\n"; local $/; return scalar <$from> }
sub changed { my ($folder) = @_; return unless -e "$ENV{HOME}/changes"; select undef, undef, undef, 0.05; open my $to, '>', "$folder/later.txt" or die "later.txt: $!"; print $to Time::HiRes::time(), "\n"; close $to }
sub logged { open my $log, '>>', "$ENV{HOME}/claude.log" or return; print $log "@_\n"; close $log }
logged('argv', (defined $copies ? ('--resume', $copies) : ()), @ARGV);
logged('in', Cwd::getcwd());
logged('program', $0);
logged('pid', $$);
logged('parent', getppid());
# As Claude Code ends where it is told to, which a Mac that goes down tells it first.
$SIG{TERM} = sub { exit 143 } if -e "$ENV{HOME}/hears-term";
logged('mark', $ENV{MOONSHIP_CHAT} // '', 'token', defined $ENV{OSC7577_TOKEN} ? 'yes' : 'no');
# Whether it may show its list of sessions, as the variable that turns it off has it.
logged('list', $ENV{CLAUDE_CODE_DISABLE_AGENT_VIEW} // 'unsaid');
# Its own sign-in, over pipes in the words of 2.1.358: it takes the code `right#one`. Who is signed in then stands in
# `signed-in` of its home, as `authorizes` there has it; one that runs already does not hear of it.
sub signed_in { open my $from, '<', "$ENV{HOME}/signed-in" or return; my $who = <$from> // ''; $who =~ s/\s+$//; return $who }
my $out = !defined signed_in();
if (@ARGV > 1 && "$ARGV[0] $ARGV[1]" eq 'auth login') {
    print "Opening browser to sign in\xe2\x80\xa6\nIf the browser didn't open, visit:\nhttps://claude.ai/oauth/authorize?code=true&state=s1\nPaste code here if prompted > ";
    while (defined(my $code = <STDIN>)) {
        $code =~ s/\s+$//;
        if ($code eq 'right#one') {
            my $who = 'ada@example.com';
            if (open my $says, '<', "$ENV{HOME}/authorizes") { $who = <$says> }
            open my $to, '>', "$ENV{HOME}/signed-in" or die "signed-in: $!"; print $to $who; close $to;
            print "Login successful.\n";
            exit 0;
        }
        if ($code =~ /#/) { print STDERR "Couldn't log in: That code wasn't accepted. Sign in again to get a new code.\n"; exit 1 }
        print "That doesn't look like the full code. Copy all of it, including the # in the middle.\n";
    }
    sleep 1 while 1;
}
# Asked to write something beside every conversation, it answers with what stands in `writes` of its home, once it
# kept what it was given in `given`.
if ("@ARGV" =~ /--output-format json --no-session-persistence/) {
    my $given = join '', <STDIN>;
    open my $to, '>', "$ENV{HOME}/given" or die "given: $!"; print $to $given; close $to;
    open my $from, '<:encoding(UTF-8)', "$ENV{HOME}/writes" or exit 1;
    print $json->encode({ type => 'result', subtype => 'success', is_error => JSON::PP::false, result => join('', <$from>) }), "\n";
    exit 0;
}
# What the conversation is called, as its person wants it, at the end of its record.
sub calls { my $name = JSON::PP->new->utf8->allow_nonref->encode($_[0]); open my $to, '>>', $file or die "$file: $!"; print $to qq({"type":"custom-title","customTitle":$name,"sessionId":"$session"}\n); close $to }
# Ends what goes on as a job in the background, as `claude stop` does.
if (@ARGV == 2 && $ARGV[0] eq 'stop') {
    for my $told (glob "\"$home\"/sessions/*.json") {
        open my $from, '<', $told or next;
        my $one = $json->decode(<$from>);
        next unless ($one->{jobId} // '') eq $ARGV[1];
        kill TERM => $one->{pid}; unlink $told; logged('stopped', $ARGV[1]);
    }
    exit 0;
}
if ($resume && !-e $file) {
    # On both, as the real one: the turn it was to be is none.
    $| = 1;
    print qq({"type":"result","subtype":"error_during_execution","is_error":true,"num_turns":0,"errors":["No conversation found with session ID: $session"],"session_id":"$session"}\n);
    print STDERR "No conversation found with session ID: $session\n";
    exit 1;
}
# It finds the one it is to copy in whichever folder that was had.
if (defined $copies) {
    my ($of) = glob "\"$home\"/projects/*/$copies.jsonl";
    if (!defined $of) { print STDERR "No conversation found with session ID: $copies\n"; exit 1 }
    $copies = $of;
}
# As strict as Claude Code: a session it keeps already is resumed, never
# named afresh.
if (!$resume && $session ne '' && -e $file) {
    print STDERR "Error: Session ID $session is already in use.\n";
    exit 1;
}
# A start that fails once, before anything is written, when told so.
if (open my $fail, '<', "$ENV{HOME}/fail-start") {
    my $why = <$fail> // '';
    unlink "$ENV{HOME}/fail-start";
    print STDERR $why || "Error: could not reach the service.\n";
    exit 1;
}
unless (grep { $_ eq '-p' } @ARGV) {
    # Its own interface in a Terminal: says it runs, tells the Terminal how
    # to resume it, and answers each line until /exit, in its transcript.
    $session ||= sprintf('%08x-1111-4111-8111-%012x', $$, time);
    $file = "$place/$session.jsonl";
    mkdir "$home"; mkdir "$home/projects"; mkdir $place;
    my $report = sub {
        return unless defined $ENV{OSC7577_TOKEN};
        require Digest::SHA; require MIME::Base64;
        my $b64 = sub { MIME::Base64::encode_base64($_[0], '') };
        my $body = 'pid=' . ($_[0] // $$) . ":time=" . time . ":argv=" . join(',', map { $b64->($_) } 'claude', '--resume', $session) . ":cwd=" . $b64->(do { require Cwd; Cwd::getcwd() });
        my $mac = Digest::SHA::sha256_hex("$body:$ENV{OSC7577_TOKEN}");
        print "\e]7577;$body:mac=$mac\e\\";
    };
    # `asks-first` in its home: it asks about the conversation before it opens
    # that, as about a long one, and nobody can tell yet which it has.
    if (unlink "$ENV{HOME}/asks-first") {
        print "This session is 2h old and 120k tokens.\n\n\xe2\x9d\xaf 1. Resume from summary (recommended)\n  2. Resume full session as-is\n";
        logged('asks first'); logged('answered first', <STDIN> =~ s/\s+$//r);
    }
    $report->();
    # It calls itself so until something is said, with no sign where it can
    # tell its Status.
    print "\e]0;Claude Code\a";
    print "Stand-in Claude Code in a terminal\n";
    logged('interactive', $session);
    my $n = 0;
    # Key by key, as a real one: Esc stops what it does.
    system('stty', '-icanon') if -t STDIN;
    require MIME::Base64;
    # The pictures pasted with what is typed, and how many there were ever.
    my ($marked, @pictures) = (0);
    my ($typed, $working, $stash, $pasted, $pastes, $menu, $box, $swallow, $picker, $deaf, $slow, $late, $ask, $fresh, $shell) = ('', 0, '', undef, 0, '', 0, 0, undef, 0, 0, 0, undef, 0, 0);
    my (@dialog, $chosen);
    # The message it thinks about, where it says nothing until it is stopped.
    my $thought;
    # Its list of models, the one in force and how hard it thinks; what the
    # list asks once more; and what it was told to do of itself: `warm` asks
    # that, `odd` has another key under the list, `stuck` opens no other
    # conversation, `heavy` opens one after a while and `hook` after longer
    # than anybody waits, its prompt empty meanwhile; `screen` draws a plan it
    # asks about as in the full screen, and has it written down as it asks,
    # `dull` does nothing on the next Return in a dialog; and of its mod,
    # `forbidden` refuses it each thing, `mute` ends its program as it is
    # asked for one, and `busy` has it write into the prompt without a word.
    # `numb` hears no Esc while it works, `stubborn` nor its mod either;
    # `soon` asks for leave as its mod is to keep it from that.
    my @models = (
        ['Default (recommended)', 'Opus 5.5 · For complex work and everyday tasks', 'claude-opus-5-5'],
        ['Opus 5.5', 'For complex work and everyday tasks', 'claude-opus-5-5'],
        ['Fable 5.2', 'For your toughest challenges', 'claude-fable-5-2'],
        ['Sonnet 5.5', 'Most efficient for simpler tasks', 'claude-sonnet-5-5'],
        ['Haiku 5.5', 'Fastest for quick answers', 'claude-haiku-5-5'],
    );
    my @efforts = qw(low medium high xhigh max);
    my ($model, $effort, $sure, %told_to) = (4, 1);
    # The ink of what it says beside its line, which the sign before that has
    # while it works, and of what it writes in the line itself: a dark theme's.
    # Told `light`, both are one, as in a light theme, and a color a person
    # chose. How many messages wait.
    my ($quiet, $hint, $waiting) = ("\e[38;2;168;168;168m", "\e[2m", 0);
    # Whether its cursor was put before what is typed (Ctrl+A).
    my $before = 0;
    my $full = grep { /^--(?:allow-)?dangerously-skip-permissions$/ } @ARGV;
    $mode = 'bypassPermissions' if grep { $_ eq '--dangerously-skip-permissions' } @ARGV;
    # Its records, each after the one before, as the conversation it opened
    # ends with one.
    my ($last, $made) = (undef, 0);
    my $uuid = sub { sprintf('%08x-7777-4777-8777-%012x', $$, ++$made) };
    my $ends = sub { my $leaf; if (open my $rows, '<', $copies // $file) { while (<$rows>) { $leaf = $1 if /"uuid":"([^"]+)"/ && !/"isSidechain":true/ } } $leaf };
    $last = $ends->();
    my ($rows, $cols) = (24, 80);
    # Sessions in the background, as `←` on an empty prompt moves one there
    # (2.1.358): each has a process with a terminal of its own, and a file in
    # `sessions` that tells of it, and whether nobody has it open. The
    # transcript of one that was left ends with where it goes on, and its own
    # begins with a copy once something is said there; until that is answered
    # its job's state names the conversation it was left from. $list: they
    # are listed; $shown: the one that is shown, with its name, which stands in
    # the rule over the prompt; $was: the one shown last, as they are listed.
    my ($list, $shown, $parked, $was, $name, @jobs) = (0, undef, undef, undef, '');
    my $title = sub { my ($words) = @_; utf8::encode($words); print "\e]0;$words\a" };
    my $entry = sub {
        my ($pid, %told) = @_;
        require Cwd;
        mkdir "$home/sessions";
        open my $to, '>', "$home/sessions/.$pid" or die "$home/sessions: $!";
        print $to $json->encode({ pid => $pid + 0, cwd => Cwd::getcwd(), status => 'idle', %told });
        close $to;
        rename "$home/sessions/.$pid", "$home/sessions/$pid.json";
    };
    # Its own record, as Claude Code 2.1.353 keeps one for each process:
    # which session it has, since when. Kept unless told `no-record`; gone as
    # it ends, by /exit or TERM.
    my $recorded = !-e "$ENV{HOME}/no-record";
    my $began = int(Time::HiRes::time() * 1000);
    # `old-version`: which one it says it is.
    my @version = do { open my $old, '<', "$ENV{HOME}/old-version"; $old ? (version => <$old> =~ s/\s+$//r) : () };
    my $record = sub { $entry->($$, kind => 'interactive', sessionId => $session, startedAt => $began, @version, @_) if $recorded };
    my $unrecord = sub { unlink "$home/sessions/$$.json" if $recorded };
    $record->();
    my $written = sub {
        my ($job, %more) = @_;
        return if $job->{theirs};
        $entry->($job->{pid}, kind => 'bg', sessionId => $job->{session}, jobId => $job->{id}, name => $job->{name}, %more);
    };
    my $keeps = sub {
        my ($job, %more) = @_;
        mkdir "$home/$_" for 'jobs', "jobs/$job->{id}";
        open my $to, '>', "$home/jobs/$job->{id}/.state" or die "job: $!";
        print $to $json->encode({ sessionId => $job->{session}, name => $job->{name}, %more });
        close $to;
        rename "$home/jobs/$job->{id}/.state", "$home/jobs/$job->{id}/state.json";
    };
    # Gives the session this process leads a terminal: its two ends.
    my $terminal = sub {
        my $mac = $^O eq 'darwin';
        open my $holds, '+<', '/dev/ptmx' or die "ptmx: $!";
        my $name = "\0" x 128;
        for ($mac ? (0x20007454, 0x20007452, 0x40807453) : (0x40045431, 0x80045430)) { ioctl $holds, $_, $name or die "a terminal: $!" }
        $name = $mac ? $name =~ s/\0.*//sr : '/dev/pts/' . unpack 'i', $name;
        open my $in, '+<', $name or die "$name: $!";
        ioctl $in, $mac ? 0x20007461 : 0x540E, 0;
        ($holds, $in)
    };
    my $start = sub {
        my ($called, $from) = @_;
        my $me = $$;
        # A service starts it: it is not below the program in the Terminal,
        # and has another's number. It runs what `behind` wrote down for it.
        pipe my $hears, my $tells or die "pipe: $!";
        my $service = fork() // die "fork: $!";
        if (!$service) {
            require POSIX;
            my $pid = fork() // POSIX::_exit(1);
            if ($pid) { syswrite $tells, "$pid\n"; POSIX::_exit(0) }
            POSIX::setsid();
            close $_ for $hears, $tells;
            open STDIN, '<', '/dev/null'; open STDOUT, '>', '/dev/null'; open STDERR, '>', '/dev/null';
            my @own = $terminal->();
            @ENV{qw(CLAUDE_CODE_SESSION_KIND MOONSHIP_TERMINAL)} = ('bg', 99);
            # `outlives` in its home: it goes on where its Terminal ended, as
            # the real one does.
            while (kill(0, $me) || -e "$ENV{HOME}/outlives") {
                if (open my $file, '<', "$home/sessions/behind-$$") { my $line = <$file>; close $file; unlink "$home/sessions/behind-$$"; system '/bin/sh', '-c', $line }
                select undef, undef, undef, 0.05;
            }
            POSIX::_exit(0);
        }
        close $tells;
        chomp(my $pid = <$hears>);
        waitpid $service, 0;
        my $job = { pid => $pid, session => sprintf('%08x-3333-4333-8333-%012x', $pid, time), name => $called };
        $job->{id} = substr $job->{session}, 0, 8;
        open my $to, '>', "$place/$job->{session}.jsonl" or die "transcript: $!";
        print $to $json->encode({ type => 'ai-title', aiTitle => $called, sessionId => $job->{session} }), "\n";
        close $to;
        $job->{from} = $from;
        $keeps->($job, defined $from ? (movedFromSessionId => $from =~ m{([^/]+)\.jsonl$}) : ());
        if (defined $from) { open my $left, '>>', $from; print $left $json->encode({ type => 'continued-in', sessionId => $session, continuedInSessionId => $job->{session} }), "\n" }
        $written->($job, unwatched => $JSON::PP::true);
        push @jobs, $job;
        $#jobs
    };
    my $sized = sub { ($rows, $cols) = ($1, $2) if -t STDIN && `stty size` =~ /^(\d+) (\d+)/ && $1 };
    $sized->();
    my $write = sub {
        open my $t, '>>', $file;
        my $job = defined $shown ? $jobs[$shown] : {};
        if (defined(my $from = delete $job->{from})) {
            open my $copy, '<', $from; print {$t} grep { !/^\{[^{]*"continued-in"/ } <$copy>;
            $job->{moved} = 1;
        } elsif (delete $job->{moved}) { $keeps->($job) }
        if (defined $copies) { open my $of, '<', $copies or die "$copies: $!"; print {$t} <$of>; undef $copies }
        print $t @_; close $t
    };
    # A row longer than the screen goes on in the next, indented.
    my $fold = sub {
        my ($row, $wide, $in) = @_;
        my @folded;
        while (length $row > $wide) {
            my $at = rindex($row, ' ', $wide);
            $at = $wide if $at <= length $in;
            push @folded, substr($row, 0, $at);
            $row = $in . (substr($row, $at) =~ s/^ //r);
        }
        (@folded, $row)
    };
    # Once told `box`, it draws its own in the last twelve rows, as Claude
    # Code's: its line between two rules, with a dim suggestion when empty;
    # what it asks, from an upper rule down to numbered answers (`menu`: a
    # new file, `menu WORDS`: a command, `menu folded`: one it shows in
    # part), higher where its words are long; or a picker (/model). What it
    # says goes on above.
    my $high = 12;
    # The keys under a dialog, over as many rows as they need.
    my $foot = sub { my ($in, $grey, $words) = @_; map { "$in$grey$_\e[0m" } $fold->($words, $cols - 2 - length $in, '') };
    # The dialog of its own questions, as Claude Code 2.1.351 draws it:
    # $ask has the questions, which one is shown (one past the last is what
    # was answered), the row the cursor is on, and of each what is ticked,
    # typed and answered. Or it has a plan, to start on or to change.
    my $plans = sub {
        my $grey = "\e[37m\e[2m";
        my $row = sub { my ($at, $words) = @_; my $on = $ask->{cursor} == $at; ($on ? "   \e[94m❯\e[0m" : '    ') . " $grey" . ($at + 1) . ".\e[0m " . ($on ? "\e[94m" : '') . "$words\e[0m" };
        my @own = split /\n/, $ask->{words};
        my @plan = map { $fold->($_, $cols - 4, '   ') } map { s/^#+ |\*\*|`//gr } split /\n/, $ask->{plan};
        my $dashes = '  ' . ('╌' x ($cols - 4));
        my @over = ("\e[94m" . ('▔' x $cols) . "\e[0m", "   \e[94m\e[1mReady to code?\e[0m", "   ${grey}Here is Claude's plan:\e[0m", '');
        my @asks = (
            '  ' . ('─' x ($cols - 4)), '   Would you like to proceed?', '', $row->(0, 'Yes, and use auto mode'), $row->(1, 'Yes, manually approve edits'),
            $row->(2, @own ? "\e[39m$own[0]" : "\e[37mTell Claude what to change"), (map { "        $_" } @own[1 .. $#own]), "        ${grey}shift+tab to approve with this feedback\e[0m", '',
            $foot->('   ', $grey, 'ctrl+g to edit in Vim · …' . substr($session, -20) . '.md · esc to cancel'),
        );
        my @plan_rows = ($dashes, (map { "   $_" } @plan), $dashes);
        return (@over, @plan_rows, '', @asks) unless $told_to{screen};
        # As Claude Code 2.1.357 does in the full screen of a low Terminal: of
        # what was said before a little stays over it, it leaves out its
        # second line, then the plan row by row, and at last its own foot.
        my @box = ($over[1], @plan_rows);
        splice @asks, 2, 1;
        my $room = $rows - 3 - @asks;
        if (@box > $room) { $#box = $room > 1 ? $room - 1 : 0; $box[-1] .= "\e[" . ($cols - 4) . "G${grey}↓\e[0m" }
        my @all = ('', '● The plan stands.', $over[0], @box, @asks);
        @all[0 .. (@all > $rows ? $rows - 1 : $#all)]
    };
    my $asks = sub {
        return $plans->() if defined $ask->{plan};
        my ($q, $n) = ($ask->{questions}[$ask->{at}], scalar @{ $ask->{questions} });
        my $grey = "\e[2m\e[37m";
        # The tabs go on in another row where they do not fit.
        my ($wide, @tabs) = (5, "  \e[1mAsk\e[0m");
        for (map({ [$ask->{questions}[$_]{header}, $ask->{said}[$_] ne '', $_ == $ask->{at}] } 0 .. $n - 1), ['Submit', 0, $ask->{at} == $n]) {
            my $named = " $_->[0]" . ($_->[1] ? ' ✔ ' : ' ');
            if ($wide + 1 + length $named > $cols - 2) { push @tabs, '  '; $wide = 2 } else { $tabs[-1] .= ' '; $wide++ }
            $wide += length $named;
            $tabs[-1] .= $_->[2] ? "\e[1m\e[7m$named\e[0m" : $named;
        }
        my @rows = ("\e[0m" . ('─' x $cols), $n == 1 ? "  \e[1mAsk\e[0m$grey · \e[0m$q->{header}" : @tabs, '');
        my $row = sub { my ($at, $words) = @_; my $on = $ask->{cursor} == $at; ($on ? "  \e[94m❯\e[0m" : '   ') . " $grey" . ($at + 1) . ".\e[0m " . ($on ? "\e[94m" : '') . "$words\e[0m" };
        if ($ask->{at} == $n) {
            push @rows, map { "  \e[1m$ask->{questions}[$_]{header}:\e[0m  " . ($ask->{said}[$_] eq '' ? "${grey}Not answered\e[0m" : $ask->{said}[$_]) } 0 .. $n - 1;
            return (@rows, '', $row->(0, 'Submit answers'), $row->(1, 'Cancel'), '', $foot->('  ', $grey, '↑/↓ to navigate · ←/→ to switch · enter to select · esc to cancel'));
        }
        my @asked = map { $fold->($_, $cols - 6, '') } split /\n/, $q->{question};
        push @rows, map { (@asked > 1 ? "  \e[2m│\e[0m " : '  ') . $_ } @asked;
        my ($many, @o) = ($q->{multiSelect}, @{ $q->{options} });
        my $box = sub { $many ? ($ask->{on}[$ask->{at}]{$_[0]} ? "\e[92m[✔]\e[0m " : '[ ] ') : '' };
        my $in = ' ' x ($many ? 11 : 7);
        for my $k (0 .. $#o) {
            push @rows, $row->($k, $box->($k) . $o[$k]{label}), map { "$in$grey$_\e[0m" } $fold->($o[$k]{description}, $cols - length($in) - 2, '');
        }
        my $own = $ask->{words}[$ask->{at}];
        my @own = split /\n/, $own;
        push @rows, $row->(scalar @o, $box->(scalar @o) . ($own eq '' ? ($ask->{cursor} == @o ? "\e[39m\e[2m" : "\e[37m") . 'Type something else' : "\e[39m$own[0]")), map { "$in$_" } @own[1 .. $#own];
        push @rows, ($ask->{cursor} > @o ? "  \e[94m❯\e[0m    " : ' ' x 7) . "\e[1m" . ($n == 1 ? 'Submit' : 'Next') . "\e[0m" if $many;
        (@rows, '', $foot->('  ', $grey, '↑/↓ to navigate · ' . ($n == 1 ? '' : '←/→ to switch · ') . ($many ? 'space to toggle' : 'enter to select') . ' · esc to cancel'))
    };
    # The list of models, what stands over the prompt and what under it.
    # What is said about them is gray and not dim, as in the theme that most
    # people have.
    my $lists_models = sub {
        my $grey = "\e[38;2;168;168;168m";
        my $row = sub { my ($k, $name, $about) = ($_[0], @{ $models[$_[0]] }); my $is = $k == $model;
            '  ' . ($picker->{at} == $k ? "\e[94m❯\e[0m" : ' ') . " $grey" . ($k + 1) . ".  \e[0m" . ($is ? "\e[92m$name ✔\e[0m" : $name) . (' ' x (23 - length($name) - ($is ? 2 : 0))) . "$grey$about\e[0m" };
        my $level = ucfirst $efforts[$picker->{effort}];
        ("\e[34m" . ('▔' x $cols) . "\e[0m", "  \e[1mSelect model\e[0m", $foot->('  ', $grey, 'Your pick is the default for new sessions. For other models, use --model.'), '',
            (map { $row->($_) } 0 .. $#models), "    $grey▸   \e[0mMore models", '', "  \e[91m◐\e[0m$grey $level effort ←/→ to adjust\e[0m", '',
            $foot->('  ', $grey, '↑/↓ to navigate · ' . ($told_to{odd} ? '' : 's to use this session only · ') . 'enter to save · esc to cancel'))
    };
    my $beside = sub { my $says = "◐ $efforts[$effort] · /effort" . ($stash ne '' ? ' · draft stashed' : ''); (' ' x ($cols - 2 - length $says)) . "$quiet$says\e[0m" };
    my %named = (default => '⏸ manual mode', acceptEdits => '⏵⏵ accept edits', plan => '⏸ plan mode', auto => '⏵⏵ auto mode', bypassPermissions => '⏵⏵ bypass permissions', dontAsk => "⏵⏵ don't ask");
    my $under = sub { $shell ? "  \e[95m! for shell mode\e[0m" : "  \e[37m$named{$mode} on$quiet" . ($typed ne '' ? '' : $working ? ' · esc to interrupt' : ' · ? for shortcuts · ← for agents') . "\e[0m" };
    my $draw = sub {
        return unless $box;
        my $rule = "\e[37m" . ('─' x $cols) . "\e[0m";
        my $upper = $name eq '' ? $rule : "\e[37m" . ('─' x ($cols - 3 - length $name)) . " $name ─\e[0m";
        my $dashes = "\e[2m" . ('╌' x $cols) . "\e[0m";
        my $shown_words = $typed; utf8::decode($shown_words);
        # A word it knows has a color of its own, a command only with the
        # cursor behind it.
        my $typed_words = $shown_words eq 'ultracode' || $shown_words =~ m{^/\w+$} && !$before ? "\e[38;2;175;135;255m$shown_words\e[0m" : $shown_words;
        # A line longer than its row goes on in the next.
        my ($first_words, @more_words) = $shown_words eq '' ? '  ' : map { $fold->("  $_", $cols - 1, '  ') } split /\n/, $shown_words, -1;
        $typed_words = substr $first_words, 2 if @more_words;
        my $own = $waiting ? 'Press up to edit queued messages' : 'Try "refactor <filepath>"';
        my $more = $menu eq 'file' ? 'Yes, allow all edits during this session' : "Yes, and don't ask again for printf $menu";
        my @answers = (" \e[34m❯\e[0m \e[2m1. \e[0mYes", $fold->("   2. $more", $cols - 1, ' ' x 6), "   \e[2m3. \e[0mNo", '', " \e[2mesc to cancel\e[0m");
        my @rows = $list
            ? (map({ "  ✻ $_->{name}" } @jobs), $rule, '❯ ' . ($typed eq '' ? "\e[2mdescribe a task for a new session\e[0m" : $shown_words), $rule, "  \e[2menter to return · space to reply · ctrl+x to remove · ? for shortcuts\e[0m")
            : $ask
            ? ($asks->(), $name eq '' ? () : $upper)
            : $sure
            ? ('  Switch model?', "  \e[2mYour next message is read whole again.\e[0m", "  \e[94m❯\e[0m 1. Yes", '    2. No')
            : $picker
            ? $lists_models->()
            : $menu eq 'file'
            ? ("\e[34m" . ('─' x $cols) . "\e[0m", ' Create file', ' b.txt', $dashes, '  1 y', $dashes, ' Do you want to create b.txt?', @answers)
            : $menu eq 'dialog'
            ? (map({ $_ eq '─' ? "\e[34m" . ('─' x $cols) . "\e[0m" : $_ eq '╌' ? $dashes : $_ } @dialog[0 .. $#dialog - 1]), @answers[0 .. $#answers - 1], "\e[2m$dialog[-1]\e[0m")
            : $menu ne ''
            ? ("\e[34m" . ('─' x $cols) . "\e[0m", ' Bash command', $fold->(" Run $menu", $cols - 1, ' '), $dashes, $menu eq 'folded' ? '   … +38 lines (ctrl+o to expand)' : map(" │ $_", $fold->("printf $menu", $cols - 4, '')), $dashes, ' Do you want to proceed?', @answers)
            : ($beside->(), $upper, ($shell ? "\e[95m! \e[0m" : $working ? "$quiet❯ \e[0m" : '❯ ') . ($typed eq '' && !$shell ? "\e[7m" . substr($own, 0, 1) . "\e[27m$hint" . substr($own, 1) . "\e[0m" : $typed_words), @more_words, $rule, $under->());
        # Of a dialog higher than the screen it shows the end, and its keys
        # whole, over as many rows as they need: right over them, in its own,
        # how much is above.
        if ($ask && @rows > $rows) {
            my @keys;
            unshift @keys, pop @rows while @rows && $rows[-1] ne '';
            pop @rows;
            my $n = @rows + 1 + @keys - $rows;
            @rows = (@rows[$n .. $#rows], "\e[93m ↑ $n more line" . ($n > 1 ? 's' : '') . "\e[0m", @keys);
        }
        if (@rows > $rows) {
            my ($n, @keys) = @rows - $rows + 1;
            unshift @keys, pop @rows while @rows && $rows[-1] ne '';
            @rows = (@rows[$n .. $#rows], "\e[93m ↑ $n more lines\e[0m", @keys);
        }
        my $now = @rows > 12 ? @rows : 12;
        unshift @rows, '' while @rows < $high || @rows < 12;
        $high = $now;
        utf8::encode($_) for @rows;
        # The cursor goes to where the next letter comes, whether it shows or
        # not; with a dialog in the line's place, back to where it was.
        my $at = $before ? 3 : @more_words ? 1 + length $more_words[-1] : 3 + length $shown_words;
        my $stays = $ask || $sure || $picker || $menu ne '' ? "\e8" : "\e[" . ($rows - 2 - ($before ? @more_words : 0)) . ';' . ($at > $cols ? $cols : $at) . 'H';
        # A whole frame at once, as Claude Code draws.
        print "\e[?2026h\e7" . join('', map { "\e[" . ($rows - $#rows + $_) . ";1H\e[2K$rows[$_]" } 0 .. $#rows) . "$stays\e[?2026l";
    };
    # What the Terminal is told as one is opened, or left for the list.
    my $opens = sub {
        ($shown, $list, $typed) = ($_[0], 0, '');
        my $job = $jobs[$shown];
        ($session, $name, $file) = ($job->{session}, $job->{name}, "$place/$job->{session}.jsonl");
        $written->($job);
        my $words = $name; utf8::encode($words);
        print "\e]7501;state=clear\e\\\e]0;$words\a\e]7501;state=clear\e\\\e]7501;state=idle:app=claude-code\e\\\e]0;$words\a";
        $draw->();
    };
    my $lists = sub {
        $was = $shown // $parked;
        $written->($jobs[$shown], unwatched => $JSON::PP::true) if defined $shown;
        ($shown, $list, $name, $typed) = (undef, 1, '', '');
        print "\e]7501;state=clear\e\\"; $title->('claude agents'); $draw->();
    };
    # The one that the job JOB goes on with, left there from another Terminal,
    # which has it open all the while.
    my $finds = sub {
        for my $told (glob "\"$home\"/sessions/*.json") {
            open my $from, '<', $told or next;
            my $one = $json->decode(<$from>);
            next unless ($one->{jobId} // '') eq $_[0];
            push @jobs, { pid => $one->{pid}, session => $one->{sessionId}, name => $one->{name}, id => $_[0], theirs => 1 };
            return $#jobs;
        }
        undef
    };
    my $say = sub { if ($box) { print "\e7\e[" . ($rows - 12) . ";1H\n$_[0]\e8" } else { print "$_[0]\n" } };
    # What was put aside comes back once a message or a command went; a line
    # for the shell and one that would be a command only with Ctrl+S.
    my $brings = sub { return if $stash eq ''; ($typed, $stash) = ($stash, ''); $shell = $typed =~ s/^!// };
    my $back = sub { $brings->() if $stash !~ m{^\s*(?:!|/[^/\s]*(?:\s|$))} };
    my $chose = sub { my $words = "❯ /model\n  ⎿  $_[0] $models[$model][0]"; utf8::encode($words); $back->(); $draw->(); $say->($words) };
    my $kept = sub { $chose->('Kept model as') };
    my $takes = sub {
        ($model, $effort) = @$picker{qw(at effort)};
        logged('took', $models[$model][0], $efforts[$effort], $picker->{good} ? 'for good' : 'for now');
        $picker = undef; $chose->('Set model to');
    };
    # What is typed while it changes to another conversation is lost.
    my $changes = sub {
        select undef, undef, undef, 0.06;
        my $lost = ''; vec($lost, fileno STDIN, 1) = 1;
        sysread STDIN, $lost, 4096 if select $lost, undef, undef, 0;
    };
    # Goes on in the conversation `$to`, told as each is: its own record, and
    # the hook a moment later.
    my $goes_on = sub {
        my ($to) = @_;
        ($session, $file) = ($to, "$place/$to.jsonl");
        $last = $ends->();
        logged("session $session");
        $record->(sessionSince => int(Time::HiRes::time() * 1000));
        if ($slow) { ($slow, $late) = (0, 1) } else { $report->() }
        # It says that it works, for a moment, and shows it a moment longer.
        print "\e]7501;state=working:app=claude-code\e\\"; $working = 1; $draw->();
        select undef, undef, undef, 0.02;
        print "\e]7501;state=idle:app=claude-code\e\\";
        select undef, undef, undef, 0.06;
        $working = 0; $draw->();
    };
    my $used = sub {
        my ($id, $name, $input) = @_;
        $json->encode({ type => 'assistant', uuid => "aa-$id", timestamp => '2026-12-16T15:00:07.000Z', message => { id => "m-$id", role => 'assistant', stop_reason => 'tool_use', content => [{ type => 'tool_use', id => "toolu_$id", name => $name, input => $input }] } }) . "\n";
    };
    # What Moonship's mod says, where it is there (below).
    my ($tells, $hears, $heard, $held) = (undef, undef, '', 0);
    my $mod_says = sub { syswrite $tells, $json->encode($_[0]) . "\n" if $tells };
    # Whether it knows of what the person is asked, and which dialog for leave
    # it told of last.
    my ($races, $drawn) = !-e "$ENV{HOME}/older-mod";
    # A question answered, the next is shown, and at last it is told.
    my $over = sub {
        my ($told, $refused) = @_;
        my $plan = $ask->{plan};
        my $input = defined $plan ? { plan => $plan } : { questions => $ask->{questions} };
        my $name = defined $plan ? 'ExitPlanMode' : 'AskUserQuestion';
        my ($id, $written, $by, $beside) = @$ask{qw(id written by beside)};
        # As Claude Code keeps them: what was answered to which question, or
        # with a no what was said to do instead.
        my $result = "The user doesn't want to proceed with this tool use.";
        my $kept = $refused ? 'User rejected tool use' : $told;
        # By the mod it reads what that said, as it says it.
        if (defined $plan && $told =~ /^to change: (.*)/s) { $result = $by ? $1 : "$result To tell you how to proceed, the user said:\n$1"; $kept = "Error: $result" }
        elsif (!defined $plan && !$refused) {
            my @q = @{ $ask->{questions} };
            $kept = { questions => \@q, annotations => $beside // {}, answers => { map { $q[$_]{question} => $ask->{said}[$_] } grep { $ask->{said}[$_] ne '' } 0 .. $#q } };
        }
        $result = $told unless $refused || $kept eq "Error: $result";
        $ask = undef;
        logged($refused ? 'declined' : "answers $told");
        $mod_says->({ over => "toolu_$id", $by ? (by => $by) : $refused ? (gone => JSON::PP::true) : defined $plan ? (gone => JSON::PP::true) : (answers => $kept->{answers}, annotations => $kept->{annotations}) }) if $races;
        $write->(($written ? '' : $used->($id, $name, $input))
            . $json->encode({ type => 'user', uuid => "ar-$id", timestamp => '2026-12-16T15:00:08.000Z', message => { role => 'user', content => [{ type => 'tool_result', tool_use_id => "toolu_$id", content => $result, is_error => $result eq $told ? JSON::PP::false : JSON::PP::true }] }, toolUseResult => $kept }) . "\n"
            . ($refused ? $json->encode({ type => 'user', uuid => "ai-$id", timestamp => '2026-12-16T15:00:09.000Z', message => { role => 'user', content => [{ type => 'text', text => '[Request interrupted by user for tool use]' }] } })
                : $json->encode({ type => 'assistant', uuid => "at-$id", timestamp => '2026-12-16T15:00:09.000Z', message => { id => "mt-$id", role => 'assistant', stop_reason => 'end_turn', content => [{ type => 'text', text => "Told: $told" }] } })) . "\n");
        print "\e]7501;state=idle:app=claude-code\e\\"; $working = 0; $draw->();
    };
    my $next = sub {
        ($ask->{at}, $ask->{cursor}) = ($ask->{at} + 1, 0);
        my @q = @{ $ask->{questions} };
        return $draw->() unless @q == 1 && $ask->{at} == 1;
        $over->("$q[0]{question} = $ask->{said}[0]");
    };
    my $planned = sub {
        my ($key) = @_;
        if ($key eq 'esc') { logged('esc'); return $over->('', 1) }
        if ($key eq 'up') { $ask->{cursor}-- if $ask->{cursor} > 0 }
        elsif ($key eq 'down') { $ask->{cursor}++ if $ask->{cursor} < 2 }
        elsif ($key eq "\r") { return $ask->{cursor} < 2 ? $over->('started ' . ($ask->{cursor} + 1)) : $ask->{words} eq '' ? $over->('', 1) : $over->("to change: $ask->{words}") }
        elsif ($ask->{cursor} == 2) { $ask->{words} .= $key }
        elsif ($key =~ /^[123]$/) { logged("chose $key"); return $over->("started $key") if $key < 3; $ask->{cursor} = 2 }
        $draw->();
    };
    my $asked = sub {
        my ($key) = @_;
        return $planned->($key) if defined $ask->{plan};
        my @q = @{ $ask->{questions} };
        my $at = $ask->{at};
        if ($key eq 'esc') { logged('esc'); return $over->('', 1) }
        if ($at == @q) {
            logged("chose $key") if $key =~ /^[12]$/;
            return $over->(join '; ', map { "$q[$_]{question} = " . ($ask->{said}[$_] eq '' ? 'none' : $ask->{said}[$_]) } 0 .. $#q) if $key eq '1';
            return $over->('', 1) if $key eq '2';
            return;
        }
        my ($many, @o) = ($q[$at]{multiSelect}, @{ $q[$at]{options} });
        my $ticked = sub { join ', ', map({ $o[$_]{label} } grep { $ask->{on}[$at]{$_} } 0 .. $#o), ($ask->{words}[$at] ne '' ? $ask->{words}[$at] : ()) };
        my $last = @o + ($many ? 1 : 0);
        if ($key eq 'up') { $ask->{cursor}-- if $ask->{cursor} > 0 }
        elsif ($key eq 'down') { $ask->{cursor}++ if $ask->{cursor} < $last }
        elsif ($key eq 'right') { return $next->() if @q > 1; $ask->{cursor} = $last if $many }
        elsif ($key eq "\r") {
            if ($many) { if ($ask->{cursor} > @o) { $ask->{said}[$at] = $ticked->(); return $next->() } }
            else { my $said = $ask->{cursor} == @o ? $ask->{words}[$at] : $o[$ask->{cursor}]{label}; if ($said ne '') { $ask->{said}[$at] = $said; return $next->() } }
        }
        elsif ($ask->{cursor} == @o) { $ask->{words}[$at] .= $key; $ask->{on}[$at]{ scalar @o } = 1 }
        elsif ($key =~ /^\d$/ && $key >= 1 && $key <= @o + 1) {
            logged("chose $key");
            if ($many) { $ask->{on}[$at]{ $key - 1 } ^= 1 }
            elsif ($key > @o) { $ask->{cursor} = $key - 1 }
            else { $ask->{said}[$at] = $o[$key - 1]{label}; return $next->() }
        }
        $draw->();
    };
    $SIG{TERM} = sub { print "\e[r"; $unrecord->(); exit 0 };
    # `leaves-late` in its home: how many seconds it takes to end as its
    # Terminal is gone.
    $SIG{HUP} = sub {
        if (open my $late, '<', "$ENV{HOME}/leaves-late") { select undef, undef, undef, <$late> }
        logged('left', $$); $unrecord->(); exit 0;
    };
    # Its Terminal got another size: it draws all anew.
    local $SIG{WINCH} = sub {
        local ($!, $?);
        $sized->();
        return unless $box;
        $high = 0;
        print "\e[r\e[2J\e[1;" . ($rows - 12) . "r";
        $draw->();
    };
    # Brought back with fg: its modes again, which its shell took back
    # while it was stopped, as a program of the whole screen sets them. One
    # that stopped itself gave its screen back: it draws all anew.
    my $gone = 0;
    # Stopped by its Terminal, the shell goes on over its frame.
    local $SIG{TSTP} = sub { local ($!, $?); print "\e[H" if $box && !$gone; kill STOP => $$ };
    local $SIG{CONT} = sub {
        local ($!, $?);
        return unless $box;
        system('stty', '-icanon', '-echo', '-ixon') if -t STDIN;
        print "\e[?2004h";
        if ($gone) { ($gone, $high) = (0, 0); print "\e[2J\e[1;" . ($rows - 12) . "r" }
        $draw->();
    };
    # Summed up, by a command typed or by the mod.
    my $compacts = sub {
        my ($about) = @_;
        print "\e]7501;state=working:app=claude-code\e\\"; $working = 1; $back->(); $draw->();
        select undef, undef, undef, 0.4;
        my ($cut, $sum) = ($uuid->(), $uuid->());
        $write->($json->encode({ type => 'system', subtype => 'compact_boundary', uuid => $cut, parentUuid => undef, logicalParentUuid => $last, isSidechain => JSON::PP::false, timestamp => '2026-12-16T15:00:03.000Z', compactMetadata => { trigger => 'manual', preTokens => 21000, postTokens => 900 } }) . "\n"
            . $json->encode({ type => 'user', uuid => $sum, parentUuid => $cut, isSidechain => JSON::PP::false, isCompactSummary => JSON::PP::true, timestamp => '2026-12-16T15:00:03.500Z', message => { role => 'user', content => 'This session is being continued from a previous conversation.' } }) . "\n");
        $last = $sum;
        print "\e]7501;state=idle:app=claude-code\e\\"; $working = 0; $draw->(); $say->('compacted');
    };
    # Moonship's mod (extensions/claude), where its folder is among those it
    # loads mods from, unless told `no-mods`, as by --safe-mode: it holds
    # Moonship's program open, and what is asked over it is done between two
    # keys, in the words of Claude Code 2.1.357. `older-mod` in its home: it
    # is one of before 0.52, which knows of no question and of no leave.
    # As many tokens as there are answers, and none before the first.
    my $context = sub {
        my $answers = 0;
        if (open my $rows, '<', $file) { while (<$rows>) { $answers++ if /"type":"assistant"/; $answers = 0 if /"isCompactSummary":true/ } }
        return { window => ($model == 4 ? 200000 : 1000000), ($answers ? (tokens => 20000 + 1000 * $answers) : ()) };
    };
    my ($modded) = -e "$ENV{HOME}/no-mods" || !$ENV{MOONSHIP_EXE} ? () : grep { -e "$_/hooks/register.js" } split /:/, $ENV{CLAUDE_CODE_PLUGIN_DIRS} // '';
    if ($modded) {
        require IPC::Open2;
        local $SIG{__WARN__} = sub { };
        # Through a program of its own, as Claude Code may begin what a mod
        # asks for.
        IPC::Open2::open2($hears, $tells, 'perl', '-e', 'exit(system(@ARGV) >> 8)', $ENV{MOONSHIP_EXE}, 'hook', 'claude-line');
        $SIG{PIPE} = 'IGNORE';
        $mod_says->({ can => ['show', 'compact', 'context', 'prompt', $races ? ('type', 'answer', 'asks', 'plan', 'stop', 'abort', 'hold') : ()], model => $models[$model][2], $races ? (mode => $mode) : () });
        logged("mod in $modded");
    }
    # As Claude Code's own: what ran is cut off, in its transcript.
    my $stops = sub {
        $write->($json->encode({ type => 'user', uuid => "ti-$$-$n", timestamp => '2026-12-16T15:00:09.000Z', message => { role => 'user', content => [{ type => 'text', text => '[Request interrupted by user]' }] } }) . "\n") if $working;
        print "\e]7501;state=idle:app=claude-code\e\\"; $say->('stopped'); ($typed, $working, $menu, $pasted) = ('', 0, '', undef); $draw->();
    };
    my $does = sub {
        my ($asked) = @_;
        my $answers = sub { $mod_says->({ n => $asked->{n}, @_ }) };
        if ($asked->{do} eq 'context') {
            my $told = $context->();
            $told->{breakdown} = {
                categories => [{ name => 'System prompt', tokens => 3000 }, { name => 'Messages', tokens => 1000 }, { name => 'Free space', tokens => 196000 }],
                memoryFiles => [{ path => "$ENV{HOME}/CLAUDE.md", type => 'Project', tokens => 40 }], totalTokens => 4000, rawMaxTokens => 200000, model => $models[$model][2], isAutoCompactEnabled => JSON::PP::true, autoCompactThreshold => 167000, autocompactSource => 'model-default',
            } if $asked->{whole};
            return $answers->(ok => $told);
        }
        if ($asked->{do} eq 'prompt') {
            my $there = $typed; utf8::decode($there);
            if (defined $asked->{takes} && $asked->{takes} eq $there =~ s/\s+$//r) { logged('mod empties'); ($typed, $there) = ('', ''); $draw->() }
            return $answers->(ok => { text => $there });
        }
        # Words go into the prompt as if typed, over those it is told of, with
        # nothing in front of it. Told `busy`, it does that and says nothing.
        if ($asked->{do} eq 'type') {
            my $there = $typed; utf8::decode($there);
            return $answers->(ok => { text => $there }) if $there ne $asked->{was} || $menu ne '' || $ask || $picker || $sure || $list;
            ($typed, $before) = ($asked->{words}, 0); utf8::encode($typed);
            logged('mod types', length $typed); $draw->();
            return delete $told_to{busy} ? undef : $answers->(ok => { typed => JSON::PP::true });
        }
        return $answers->(ok => $drawn) if $asked->{do} eq 'asks';
        # Nothing it asks comes up until `go`, where none stands there yet.
        if ($asked->{do} eq 'hold') {
            if (delete $told_to{soon}) { print "\e]7501;state=blocked:app=claude-code:kind=permission\e\\"; $menu = 'file'; $draw->() }
            my $no = $menu ne '' || $ask;
            logged($no ? 'mod cannot hold' : 'mod holds');
            return $answers->(ok => $no ? JSON::PP::false : JSON::PP::true);
        }
        if ($asked->{do} eq 'go') { logged('mod goes'); return $answers->(ok => undef) }
        # What it runs in the background ends, by its name: none that is gone.
        if ($asked->{do} eq 'stop') {
            logged('mod stops', $asked->{task});
            return $answers->($asked->{task} =~ /^gone/ ? (error => "No task found with ID: $asked->{task}") : (ok => undef));
        }
        if ($asked->{do} eq 'abort') { logged('mod aborts'); $stops->() unless $told_to{stubborn}; return $answers->(ok => undef) }
        if (delete $told_to{mute}) { close $_ for $tells, $hears; ($tells, $hears) = (); return }
        # The chat's answer to what stands there: the dialog goes.
        if ($asked->{do} eq 'answer') {
            return $answers->(ok => JSON::PP::false) unless $ask && $asked->{id} eq "toolu_$ask->{id}";
            if (defined $ask->{plan}) {
                $ask->{by} = 'chat';
                logged('mod sends back');
                $over->("to change: $asked->{words}");
                return $answers->(ok => JSON::PP::true);
            }
            my ($result, @q) = ($asked->{result}, @{ $ask->{questions} });
            @$ask{qw(by beside said)} = ('chat', $result->{annotations}, [map { $result->{answers}{ $_->{question} } // '' } @q]);
            logged('mod answers', $json->encode($result->{annotations}));
            $over->(join '; ', map { "$q[$_]{question} = " . ($ask->{said}[$_] eq '' ? 'none' : $ask->{said}[$_]) } 0 .. $#q);
            return $answers->(ok => JSON::PP::true);
        }
        return $answers->(error => 'session.load: refused by a hook') if $told_to{forbidden};
        return $answers->(error => 'a turn is running') if $working && $menu eq '' && !$ask;
        return $answers->(error => 'a turn, a dialog or another machine holds the conversation; it is swapped between turns') if $held || $working || $menu ne '' || $ask || $picker || $sure || $list;
        return $answers->(error => 'Not enough messages to compact.') if $asked->{do} eq 'compact' && $told_to{few};
        if ($asked->{do} eq 'compact') { logged('mod compacts', $asked->{words} // ''); $answers->(ok => {}); return $compacts->() }
        my $to = $asked->{id} // sprintf('%08x-3333-4333-8333-%012x', $$, int(Time::HiRes::time() * 1000));
        return $answers->(error => "no conversation $to") if $asked->{id} && !-e "$place/$to.jsonl";
        logged('mod shows', $asked->{id} // 'a new one');
        select undef, undef, undef, 2.5 if delete $told_to{heavy};
        # What stands in the prompt, and what was put aside, stay there.
        $goes_on->($to); $draw->(); $say->('shown'); $answers->(ok => { id => $to });
    };
    # What came for the mod is done.
    my $hear = sub {
        if (!sysread $hears, $heard, 65536, length $heard) { close $_ for $tells, $hears; ($tells, $hears) = (); return }
        $does->($json->decode($1)) while $heard =~ s/^([^\n]*)\n//;
    };
    # A message waits until the files are kept, by the mod, and for as long
    # as `holds` is in its home: the mod hears what it is asked meanwhile.
    my $keeps_files = sub {
        logged("keeps $session"); $held = 1;
        open my $keeps, '-|', "\"\$MOONSHIP_EXE\" chat keep claude $session </dev/null 2>/dev/null" or die;
        while ($keeps || -e "$ENV{HOME}/holds") {
            my $ready = '';
            vec($ready, fileno $_, 1) = 1 for grep { defined } $keeps, $hears;
            next if select($ready, undef, undef, 0.02) <= 0;
            $hear->() if $hears && vec($ready, fileno $hears, 1);
            if ($keeps && vec($ready, fileno $keeps, 1) && !sysread $keeps, my $said, 4096) { close $keeps; undef $keeps }
        }
        $held = 0;
    };
    # `begins` in its home: the words behind `--` it was started with are its
    # first message, as if they had been typed.
    my @first;
    if (-e "$ENV{HOME}/begins") {
        my ($at) = grep { $ARGV[$_] eq '--' } 0 .. $#ARGV;
        @first = (split(//, join ' ', @ARGV[$at + 1 .. $#ARGV]), "\r") if defined $at;
    }
    my $read = sub {
        if (@first) { $_[0] = shift @first; return 1 }
        while ($hears) {
            my $ready = '';
            vec($ready, $_, 1) = 1 for fileno STDIN, fileno $hears;
            next if select($ready, undef, undef, undef) < 0;
            last unless vec($ready, fileno $hears, 1);
            $hear->();
        }
        my $n; do { $n = sysread(STDIN, $_[0], 1) } while !defined $n && $!{EINTR}; $n
    };
    # Its own box at the screen's foot, as Claude Code draws it: from the
    # start where `boxed` is in its home, else once told `box`.
    # `hears-keys` in its home: it asks to hear whether its Terminal has the keys, as the real one does.
    my $boxes = sub { ($box, $typed) = (1, ''); system('stty', '-echo', '-ixon') if -t STDIN; print "\e[?1004h" if -e "$ENV{HOME}/hears-keys"; print "\e[?2004h\e[2J\e[1;" . ($rows - 12) . "r"; $draw->() };
    $boxes->() if -e "$ENV{HOME}/boxed";
    # `comes-back` in its home: what it writes by itself as it opens a
    # conversation again, at the time it is.
    if ($resume && open my $back, '<', "$ENV{HOME}/comes-back") {
        require POSIX;
        my $now = POSIX::strftime('%Y-%m-%dT%H:%M:%S', gmtime) . sprintf '.%03dZ', Time::HiRes::time() * 1000 % 1000;
        $write->(join '', map { s/NOW/$now/gr } <$back>);
        # It works for as long as it reads that. `comes-back-slowly` in its
        # home: how long it stands at its prompt before, and how long it works.
        my ($rests, $works) = (0, 0.3);
        if (open my $slowly, '<', "$ENV{HOME}/comes-back-slowly") { ($rests, $works) = split ' ', <$slowly> }
        if ($rests) { print "\e]7501;state=idle:app=claude-code\e\\"; logged('rests as it is back'); select(undef, undef, undef, $rests) }
        print "\e]7501;state=working:app=claude-code\e\\";
        logged('works as it is back');
        select(undef, undef, undef, $works);
        print "\e]7501;state=idle:app=claude-code\e\\";
    }
    # `asks` in its home: a question stands where its prompt does as it begins.
    if (unlink "$ENV{HOME}/asks") { $menu = 'file'; $draw->() }
    while ($read->(my $key)) {
        if ($key eq "\e") {
            # A paste comes whole between its marks; Esc alone stops. A key
            # ends where its sequence does: what is typed right behind it is
            # the person's.
            my $more = '';
            while (length $more < 5 && $more !~ /^\[[0-?]*[@-~]/) { my $ready = ''; vec($ready, 0, 1) = 1; last unless select($ready, undef, undef, 0.05); sysread(STDIN, my $b, 1) or last; $more .= $b }
            if ($more =~ /^\[([IO])$/) { logged($1 eq 'I' ? 'keys here' : 'keys gone'); next }
            if ($more eq '[200~') {
                my $paste = '';
                $paste .= $key while $paste !~ /\e\[201~$/ && sysread(STDIN, $key, 1);
                $paste =~ s/\e\[201~$//; $paste =~ s/\r\n?/\n/g;
                if ($ask) { logged('pasted', length $paste); my $words = $paste; utf8::decode($words); $asked->($words); $fresh = Time::HiRes::time(); next }
                # A line that is the path of a picture is taken out, and a mark
                # for it stands before the rest, as Claude Code does.
                my ($marks, @kept) = ('');
                for my $row (split /\n/, $paste, -1) {
                    my $bytes = '';
                    if ($row =~ m{^/} && open my $from, '<:raw', $row) { local $/; $bytes = <$from> // '' }
                    if ($bytes =~ /^(?:\x89PNG|\xff\xd8\xff)/) { push @pictures, $bytes; $marks .= '[Image #' . ++$marked . '] ' } else { push @kept, $row }
                }
                if ($marks ne '') { $paste = join "\n", @kept; $typed .= $marks; select undef, undef, undef, 0.1 }
                my $lines = () = $paste =~ /\n/g;
                if ($lines > 1) { $pasted = $paste; $pastes++; $typed .= "[Pasted text #$pastes +" . ($lines + 1) . " lines]" } else { $typed .= $paste }
                $before = 0; logged('pasted', length $paste); $draw->(); next
            }
            if ($sure) { ($sure, $picker) = (0, undef); $kept->(); next }
            if ($picker) {
                my %by = ('[A' => [at => -1, $#models], '[B' => [at => 1, $#models], '[C' => [effort => 1, $#efforts], '[D' => [effort => -1, $#efforts]);
                if (my $step = $by{$more}) { my ($what, $by, $most) = @$step; my $to = $picker->{$what} + $by; $picker->{$what} = $to if $to >= 0 && $to <= $most; $draw->() }
                elsif ($more eq '') { $picker = undef; $kept->() }
                next
            }
            # Asked for leave, the same key gives it for the whole session.
            if ($more eq '[Z') {
                if ($menu ne '') { logged('allowed for the session'); $menu = ''; $draw->(); next }
                my @round = ('default', 'acceptEdits', 'plan', ($full ? 'bypassPermissions' : ()), 'auto');
                my ($at) = grep { $round[$_] eq $mode } 0 .. $#round;
                $mode = $round[(($at // -1) + 1) % @round];
                logged("mode $mode"); $draw->(); $mod_says->({ mode => $mode }) if $races; next
            }
            if ($list) { if ($more ne '') { } elsif ($typed ne '') { $typed = ''; $draw->() } else { logged('back'); $opens->($parked) } next }
            # Left on an empty line goes to the list, once it left its own there.
            if ($more eq '[D' && defined $parked && $typed eq '' && !$ask && $menu eq '') { logged('left'); $lists->(); next }
            if ($ask) { $asked->({ '' => 'esc', '[A' => 'up', '[B' => 'down', '[C' => 'right' }->{$more} // ''); next }
            logged('esc');
            # Before it answered, the words are back in the prompt, and its
            # transcript says nothing of it.
            if (defined $thought) {
                print "\e]7501;state=idle:app=claude-code\e\\"; ($typed, $working, $thought) = ($thought, 0, undef);
                utf8::encode($typed); $draw->(); next;
            }
            next if $working && ($told_to{numb} || $told_to{stubborn});
            $stops->(); next
        }
        if ($ask) {
            $key = "\r" if $key eq "\n";
            # A Return that comes too soon after a paste does nothing.
            if ($key eq "\r" && Time::HiRes::time() - $fresh < 0.06) { logged('dropped'); next }
            if ($key eq "\r" && delete $told_to{dull}) { logged('not taken'); next }
            $asked->($key); next
        }
        # Told `early`, it drops the next key, as one that comes right as its
        # question does.
        if ($menu ne '' && delete $told_to{early}) { logged("dropped $key"); next }
        if ($menu ne '') {
            if ($key =~ /^[1-3]$/) { logged("chose $key"); $menu = ''; my $then = $chosen; undef $chosen; $then && $key ne '3' ? $then->() : $draw->() }
            next;
        }
        # Return, too, chooses in the list, and for good.
        if ($sure) { if ($key =~ /[\r\n1]/) { $sure = 0; $takes->() } next }
        if ($picker) {
            next unless $key eq 's' && !$told_to{odd} || $key =~ /[\r\n]/;
            $picker->{good} = $key ne 's';
            if ($told_to{warm} && $picker->{at} != $model) { $sure = 1; $draw->() } else { $takes->() }
            next;
        }
        # A number opens the session in that place of the list, and Return the
        # one that was shown; what is written there begins one, but for `=JOB`,
        # which stands for the row of that one.
        if ($list) {
            if ($key =~ /^[1-9]$/ && $typed eq '' && $jobs[$key - 1]) { logged("opened $key"); $opens->($key - 1) }
            elsif ($key =~ /[\r\n]/ && $typed eq '') { logged('returned'); $opens->($was) }
            elsif ($key =~ /[\r\n]/ && $typed =~ /^=(\w+)$/ && defined(my $at = $finds->($1))) { logged("opened $1"); $opens->($at) }
            elsif ($key =~ /[\r\n]/) { logged('task', $typed); $typed = ''; $draw->() }
            else { $typed .= $key; $draw->() }
            next;
        }
        # Ctrl+S puts what is typed aside, and brings it back.
        if ($key eq "\x13") { logged('stash'); if ($typed ne '') { ($stash, $typed, $shell) = ($shell ? "!$typed" : $typed, '', 0) } elsif (!$shell) { $brings->() } $draw->(); next }
        # `!` first has the line go to the shell, and stands where the sign
        # was. It stays there with nothing behind it, whatever takes the
        # words away, until it is taken away itself.
        if ($key eq '!' && $typed eq '' && !$shell) { $shell = 1; $draw->(); next }
        if ($key eq "\x7f") { if ($typed ne '') { chop $typed } else { $shell = 0 } $draw->(); next }
        if ($shell && $key =~ /[\r\n]/) { logged('shell', $typed); ($typed, $shell) = ('', 0); $draw->(); next }
        if ($key eq "\x01") { $before = 1; $draw->(); next }
        $before = 0;
        if ($key eq "\x15") { $typed = ''; $draw->(); next }
        # As on a busy computer: a letter shows that long after it was typed.
        if ($key !~ /[\r\n]/) { $typed .= $key; if (open my $from, '<', "$ENV{HOME}/draws-late") { select undef, undef, undef, <$from> } $draw->(); next }
        # Told `deaf`, one Return does nothing: the words stay.
        if ($deaf) { $deaf = 0; logged('unheard'); next }
        my $line = defined $pasted ? $typed =~ s/\[Pasted text #\d+ \+\d+ lines\]/$pasted/r : $typed;
        $line =~ s/ $// if @pictures;
        my @with = map { { type => 'image', source => { type => 'base64', media_type => /^\x89/ ? 'image/png' : 'image/jpeg', data => MIME::Base64::encode_base64($_, '') } } } @pictures;
        ($typed, $pasted, @pictures) = ('', undef);
        $draw->();
        utf8::decode($line);
        if ($line eq '') { logged('empty'); next }
        # Done a while later, as by someone else meanwhile. Another size of
        # the Terminal ends a sleep.
        if ($line =~ s/^in (\d+) //) { my $then = time + $1; sleep 1 while time < $then }
        if ($line eq '/exit') { print "\e[r"; $unrecord->(); exit 0 }
        if ($line eq 'box') { $boxes->(); $say->('boxed'); next }
        # A command of the person's own runs in place of the one it came with,
        # which has other names, too.
        if ($line =~ m{^/(\w+)} && -e "$home/commands/$1.md") { logged('own command', $line); $back->(); $draw->(); $say->("ran your own $line"); next }
        $line =~ s{^/continue (?=\S+$)}{/resume }; $line = '/clear' if $line =~ m{^/(?:new|reset)$};
        # A new conversation, as /clear begins one: told the Terminal.
        # Told `slow`, the next /clear tells the Terminal only after the
        # message that follows it, as a slow hook of Claude Code's does.
        if ($line eq '/clear' && defined $shown) {
            # In the background the same process goes on, and nothing but its
            # file tells which session it has now.
            my $job = $jobs[$shown];
            $job->{session} = $session = sprintf('%08x-4444-4444-8444-%012x', $job->{pid}, time);
            $file = "$place/$session.jsonl";
            delete @$job{qw(from moved)}; $keeps->($job);
            print "\e]7501;state=working:app=claude-code\e\\";
            $written->($job);
            $title->('Claude Code'); print "\e]7501;state=idle:app=claude-code\e\\"; $title->($name);
            $say->('cleared'); next;
        }
        # Another begun in the background, with words of its own.
        if ($line =~ /^start (\S+) (.+)$/) {
            my ($called, $words) = ($1, $2);
            my $job = $jobs[$start->($called)];
            open my $to, '>>', "$place/$job->{session}.jsonl"; my $k = $job->{id};
            print $to $json->encode({ type => 'user', uuid => "ju-$k", timestamp => '2026-12-16T14:00:00.000Z', message => { role => 'user', content => $words } }), "\n";
            print $to $json->encode({ type => 'assistant', uuid => "ja-$k", timestamp => '2026-12-16T14:00:02.000Z', message => { id => "msg_$k", role => 'assistant', stop_reason => 'end_turn', content => [{ type => 'text', text => "Background answer to: $words" }] } }), "\n";
            close $to;
            $say->('started'); next;
        }
        # Left for the list: what the Terminal showed goes on in the
        # background, the first time in a session of its own there. `told`:
        # with the hook of Moonship's before 0.19.1, that tells this Terminal
        # of it. `late`: what tells of it is written down a moment after.
        if ($line =~ /^park(?: (\S+)(?: (told|late))?)?$/) {
            if (!defined $shown && !defined $parked) {
                my ($called, $how) = ($1 // 'Alpha', $2 // '');
                $parked = $start->($called, $file);
                my $own = $session;
                my $down = sub { $entry->($$, kind => 'interactive', sessionId => $own, name => $called, parkedJobId => $jobs[$parked]{id}) };
                $down->() unless $how eq 'late';
                $lists->();
                if ($how eq 'late') { select undef, undef, undef, 0.4; $down->() }
                if ($how eq 'told') { $session = $jobs[$parked]{session}; $report->($jobs[$parked]{pid}) }
            } else { $lists->() }
            next;
        }
        # Run by the session shown, where that is: in the background.
        if ($line =~ /^behind (.+)$/ && defined $shown) {
            my $at = "$home/sessions/behind-$jobs[$shown]{pid}";
            open my $to, '>', "$at.new"; print $to $1; close $to; rename "$at.new", $at;
            $say->('left to it'); next;
        }
        # The session shown is called something else from now on.
        if ($line =~ /^name (\S+)$/ && defined $shown) {
            my $job = $jobs[$shown]; $job->{name} = $name = $1;
            $written->($job);
            $title->($name); $say->('named'); next;
        }
        # Stopped as Claude Code stops itself on Ctrl+Z: its screen and modes
        # given back, its one line, and then its whole group stopped, so that
        # its shell's prompt is all that shows of it.
        if ($line eq 'stop itself') {
            $gone = 1;
            system('stty', 'icanon', 'echo') if -t STDIN;
            print "\e[?2004l\e[r\e[2J\e[H", "Claude Code is suspended. Run `fg` to bring it back\n";
            logged('stopping');
            kill 'TSTP', -getpgrp();
            next;
        }
        # Suspended and back: its Status goes, and comes again.
        if ($line eq 'suspend') { print "\e]7501;state=clear\e\\"; select undef, undef, undef, 0.5; print "\e]7501;state=idle:app=claude-code\e\\"; $say->('back'); next }
        if ($line eq '/clear') { $changes->(); $goes_on->(sprintf('%08x-2222-4222-8222-%012x', $$, int(Time::HiRes::time() * 1000))); $back->(); $draw->(); $say->('cleared'); next }
        # Another conversation of this folder, opened in place of the one it
        # shows; that one stays as it is.
        if ($line =~ m{^/resume (\S+)$}) {
            my $to = $1;
            logged("resume $to");
            if ($told_to{stuck} || !-e "$place/$to.jsonl") { $back->(); $draw->(); $say->("No conversation found with session ID: $to"); next }
            select undef, undef, undef, 2.5 if delete $told_to{heavy};
            if (delete $told_to{hook}) { $back->(); $draw->(); select undef, undef, undef, 11 }
            $changes->(); $goes_on->($to); $back->(); $draw->(); $say->('resumed'); next;
        }
        # It goes on in another folder, the same process with the same
        # conversation, and says so. `distrusts` in its home: it asks about
        # the folder first.
        if ($line =~ m{^/cd(?: (.+))?$}) {
            my $to = $1 // $ENV{HOME}; utf8::encode($to); logged('cd', $to);
            my $answer = sub { my $words = "❯ /cd "; utf8::encode($words); my $sign = "  ⎿  "; utf8::encode($sign); $back->(); $draw->(); $say->("$words$to\n$sign$_[0]") };
            if ($told_to{stuck} || !-d $to) { $answer->("$to is no folder"); next }
            my $goes = sub { chdir $to or die "$to: $!"; $there{cwd} = Cwd::getcwd() if %there; $answer->("Moved to $to") };
            if (-e "$ENV{HOME}/distrusts") {
                ($menu, $chosen) = ('dialog', $goes);
                my $asked = $to; utf8::decode($asked);
                @dialog = ('─', ' Do you trust the files in this folder?', " $asked", '', ' esc to cancel');
                $draw->();
            } else { $goes->() }
            next;
        }
        # At once, also while an answer runs: then it says so over its prompt.
        if ($line =~ m{^/rename (.+)$}) {
            my $words = $1; my $name = $words; utf8::encode($name); logged('rename', $name);
            calls($words); $back->(); $draw->();
            my $said = "❯ /rename "; my $sign = "\n  ⎿  "; utf8::encode($_) for $said, $sign;
            $say->($working ? "Session renamed to: $name" : "$said$name${sign}Session renamed to: $name"); next;
        }
        if ($line =~ m{^/compact(?: (.+))?$}) {
            my $about = $1 // ''; utf8::encode($about); logged('compact', $about);
            if ($told_to{few}) { my $words = "❯ /compact\n  ⎿  Not enough messages to compact."; utf8::encode($words); $back->(); $draw->(); $say->($words); next }
            $compacts->(); next;
        }
        if ($line =~ /^(warm|odd|stuck|heavy|hook|screen|dull|forbidden|mute|early|few|busy|numb|stubborn|soon)$/) { $told_to{$1} = 1; logged('told to', $1); $say->('minded'); next }
        # `claude -p` run by its own Bash tool: below it, with the same
        # secret, it tells of a session of its own while it runs.
        if ($line eq 'nested') {
            my $child = fork() // die "fork: $!";
            if (!$child) {
                $session = sprintf('%08x-5555-4555-8555-%012x', $$, time);
                logged("nested $session");
                $report->();
                select undef, undef, undef, 1;
                require POSIX; POSIX::_exit(0);
            }
            waitpid $child, 0;
            $say->('nested'); next;
        }
        # Another one that an agent starts below this one to try it: with a
        # session and a mod of its own, which logs what it is asked.
        if ($line eq 'another') {
            my $child = fork() // die "fork: $!";
            if (!$child) {
                $entry->($$, kind => 'interactive', sessionId => sprintf('%08x-6666-4666-8666-%012x', $$, time));
                require IPC::Open2;
                IPC::Open2::open2(my $asked, my $says, $ENV{MOONSHIP_EXE}, 'hook', 'claude-line');
                syswrite $says, $json->encode({ can => ['show', 'compact', 'context'] }) . "\n";
                while (<$asked>) { s/\s+$//; logged('another asked', $_) }
                require POSIX; POSIX::_exit(0);
            }
            $say->('another'); next;
        }
        # What it proposes to say next, once its answer is there.
        if ($line =~ /^proposes (.+)$/) { my $words = $1; $say->('proposed'); utf8::decode($words); $mod_says->({ proposes => $words }); next }
        # Works, or rests again, and tells nobody, as one of before it told
        # its Status.
        if ($line =~ /^(works|rests) untold$/) { $working = $1 eq 'works'; $draw->(); $say->($line); next }
        # Draws for so many seconds, as something that turns or counts them.
        if ($line =~ /^moves for (\d+)$/) { for my $n (1 .. $1 * 10) { $say->("moves $n"); select undef, undef, undef, 0.1 } next }
        # Starts a command: `apart`, in a session of its own, as one it leaves
        # in the background; else in its own, as an MCP server.
        if ($line =~ /^runs( apart)? (.+)$/) {
            my ($apart, $command) = ($1, $2);
            my $child = fork() // die "fork: $!";
            if (!$child) {
                require POSIX;
                POSIX::setsid() if $apart;
                open STDIN, '<', '/dev/null'; open STDOUT, '>', '/dev/null'; open STDERR, '>', '/dev/null';
                exec '/bin/sh', '-c', $command;
            }
            logged('runs', $child); $say->('it runs'); next;
        }
        if ($line eq 'slow') { $slow = 1; $say->('slow'); next }
        if ($line eq 'light') { $quiet = $hint = "\e[38;2;98;114;164m"; $draw->(); $say->('minded'); next }
        if ($line =~ /^menu(?: (.+))?$/) { $menu = $1 // 'file'; $draw->(); next }
        # Asks with a dialog the test wrote row by row as Claude Code draws it,
        # a rule and a dashed row by one of their signs, its keys last. Its
        # Status, the first row, comes before the dialog does. What the mod
        # tells of it is in `NAME-asks`, as it comes to stand there.
        if ($line =~ /^dialog (\w+)$/) {
            require MIME::Base64;
            my $name = $1;
            open my $rows, '<', "$ENV{HOME}/records/$name.jsonl" or die "no dialog $name";
            chomp(my $told = <$rows>);
            print "\e]7501;state=blocked:app=claude-code:kind=permission:msg=" . MIME::Base64::encode_base64($told, '') . "\e\\";
            select undef, undef, undef, 0.2;
            chomp(@dialog = <$rows>);
            utf8::decode($_) for @dialog;
            if ($races && open my $asks, '<', "$ENV{HOME}/records/$name-asks.jsonl") {
                while (<$asks>) { my $said = $json->decode($_); $drawn = $said->{asks}; $mod_says->($said) }
            }
            $menu = 'dialog'; $draw->(); next;
        }
        # Asks what the test wrote, as the tool AskUserQuestion is given it.
        if ($line =~ /^ask (\w+)$/) {
            require MIME::Base64;
            open my $asking, '<', "$ENV{HOME}/records/$1.jsonl" or die "no question $1";
            my $q = $json->decode(join '', <$asking>);
            $ask = { id => "$$-" . ++$n, questions => $q, at => 0, cursor => 0, said => [map { '' } @$q], words => [map { '' } @$q], on => [map { {} } @$q] };
            my $msg = "answer: $q->[0]{question} (" . join(' · ', map { $_->{label} } @{ $q->[0]{options} }) . ')';
            $msg =~ s/\n/ /g; utf8::encode($msg);
            $mod_says->({ question => "toolu_$ask->{id}", questions => $q }) if $races;
            $write->($json->encode({ type => 'user', uuid => "ua-$ask->{id}", timestamp => '2026-12-16T15:00:06.000Z', message => { role => 'user', content => 'Ask me' } }) . "\n");
            print "\e]7501;state=blocked:app=claude-code:kind=question:msg=" . MIME::Base64::encode_base64($msg, '') . "\e\\";
            $working = 1; $draw->(); next
        }
        # Asks to start on the plan the test wrote, which it keeps in a file.
        if ($line =~ /^plan (\w+)(?: (\w+))?$/) {
            require MIME::Base64;
            my ($shown, $kept) = map { open my $from, '<:encoding(UTF-8)', "$ENV{HOME}/records/$_.md" or die "no plan $_"; join '', <$from> } $1, $2 // $1;
            my $path = "$home/plans/a-plan-of-$session.md";
            mkdir "$home/plans";
            open my $to, '>:encoding(UTF-8)', $path or die "$path: $!"; print $to $kept; close $to;
            $ask = { id => "$$-" . ++$n, plan => $shown, cursor => 0, words => '' };
            $write->($json->encode({ type => 'user', uuid => "ua-$ask->{id}", timestamp => '2026-12-16T15:00:06.000Z', message => { role => 'user', content => 'Plan it' } }) . "\n"
                . qq({"parentUuid":"ua-$ask->{id}","isSidechain":false,"attachment":{"type":"plan_mode","reminderType":"full","isSubAgent":false,"planFilePath":"$path","planExists":false},"type":"attachment","uuid":"up-$ask->{id}","timestamp":"2026-12-16T15:00:06.000Z"}\n)
                . ($told_to{screen} ? $used->($ask->{id}, 'ExitPlanMode', { plan => $kept, planFilePath => $path }) : ''));
            $ask->{written} = $told_to{screen};
            $mod_says->({ question => "toolu_$ask->{id}", plan => $kept }) if $races;
            print "\e]7501;state=blocked:app=claude-code:kind=permission:msg=" . MIME::Base64::encode_base64('approve plan', '') . "\e\\";
            $working = 1; $draw->(); next
        }
        if ($line eq '/model') { $picker = { at => $model, effort => $effort }; $draw->(); next }
        if ($line eq 'swallow') { $swallow = 1; $say->('swallowing'); next }
        if ($line eq 'deaf') { $deaf = 1; $say->('deaf'); next }
        # What its hooks tell Moonship: `status working` and the like.
        if (my ($state, $more) = $line =~ /^status (\w+)(?: (.+))?$/) { $working = $state =~ /^(working|blocked)$/; $waiting = 0 unless $working; print "\e]7501;state=$state:app=claude-code" . ($more ? ":$more" : '') . "\e\\"; $say->('told'); $draw->(); next }
        # Records the test wrote, as Claude Code writes them while it works.
        if ($line =~ /^append (\w+)$/) {
            open my $records, '<', "$ENV{HOME}/records/$1.jsonl" or die "no records $1";
            $write->(my $all = join '', <$records>);
            $last = $1 while $all =~ /"uuid":"([^"]+)"/g;
            $say->('appended'); next
        }
        # What the mod tells, as the test wrote it, a line each.
        if ($line =~ /^tells (\w+)$/) {
            open my $told, '<', "$ENV{HOME}/records/$1.jsonl" or die "nothing to tell $1";
            $mod_says->($json->decode($_)) while <$told>;
            $say->('told it'); next
        }
        # A turn that writes files of its folder, a comma between two, at the
        # times it does; while `holds` is in its home it goes on. One that
        # `leaves` a command in the background says at its end that it works
        # still, with this alone to tell it by, until its next turn.
        if ($line =~ /^(writes|leaves) (\S+ .+)$/) {
            my ($left, $since, @files) = ($1 eq 'leaves', int(Time::HiRes::time() * 1000), map { [split / /, $_, 2] } split /, /, $2);
            my ($path, $words) = @{ $files[-1] };
            my $now = sub { my $t = Time::HiRes::time(); require POSIX; POSIX::strftime('%Y-%m-%dT%H:%M:%S', gmtime $t) . sprintf '.%03dZ', ($t - int $t) * 1000 };
            $n++;
            my ($last, $asked, $answered) = ($ends->(), $uuid->(), $uuid->());
            print "\e]7501;state=working:app=claude-code\e\\";
            $write->($json->encode({ type => 'user', uuid => $asked, parentUuid => $last, timestamp => $now->(), message => { role => 'user', content => $line } }) . "\n");
            select undef, undef, undef, 0.4;
            select undef, undef, undef, 0.05 until files_kept(Cwd::getcwd(), $session, $since);
            for (@files) { open my $to, '>', $_->[0] or die "$_->[0]: $!"; print $to "$_->[1]\n" }
            select undef, undef, undef, 0.1;
            select undef, undef, undef, 0.05 while -e "$ENV{HOME}/holds";
            $write->($json->encode({ type => 'assistant', uuid => $answered, parentUuid => $asked, timestamp => $now->(), message => { id => "msg_term_$n", role => 'assistant', stop_reason => 'end_turn', content => [{ type => 'text', text => "Wrote $path: $words" }] } }) . "\n");
            print "\e]7501;state=" . ($left ? 'working' : 'idle') . ':app=claude-code' . ($left ? ':msg=' . MIME::Base64::encode_base64('1 shell still running', '') : '') . "\e\\";
            $say->("wrote $words"); next;
        }
        if ($line =~ /^checks (\d+) (.+)$/) {
            my ($exit, $command, $since) = ($1, $2, int(Time::HiRes::time() * 1000));
            my $now = sub { my $t = Time::HiRes::time(); require POSIX; POSIX::strftime('%Y-%m-%dT%H:%M:%S', gmtime $t) . sprintf '.%03dZ', ($t - int $t) * 1000 };
            $n++;
            my ($last, $asked, $called, $gave, $answered) = ($ends->(), map { $uuid->() } 1 .. 4);
            my $row = sub { my ($id, $after, %more) = @_; $write->($json->encode({ uuid => $id, parentUuid => $after, timestamp => $now->(), cwd => Cwd::getcwd(), permissionMode => $mode, %more }) . "\n") };
            print "\e]7501;state=working:app=claude-code\e\\";
            $row->($asked, $last, type => 'user', message => { role => 'user', content => $line });
            select undef, undef, undef, 0.4;
            select undef, undef, undef, 0.05 until files_kept(Cwd::getcwd(), $session, $since);
            $row->($called, $asked, type => 'assistant', message => { id => "msg_term_$n", role => 'assistant', stop_reason => 'tool_use', content => [{ type => 'tool_use', id => "toolu_t$n", name => 'Bash', input => { command => $command } }] });
            my $printed = printed();
            my $said = $exit ? "Exit code $exit\n$printed" : $printed;
            $row->($gave, $called, type => 'user', message => { role => 'user', content => [{ type => 'tool_result', tool_use_id => "toolu_t$n", content => $said, is_error => $exit ? JSON::PP::true : JSON::PP::false }] }, toolUseResult => $exit ? "Error: $said" : { stdout => $printed, stderr => '', interrupted => JSON::PP::false });
            changed('.');
            select undef, undef, undef, 0.1;
            $row->($answered, $gave, type => 'assistant', message => { id => "msg_term_${n}b", role => 'assistant', stop_reason => 'end_turn', content => [{ type => 'text', text => "ran $command" }] });
            print "\e]7501;state=idle:app=claude-code\e\\";
            $say->("ran $command"); next;
        }
        # `makes FOLDER [FILE]`: it makes a folder with Git in it, and a file
        # beside that.
        if ($line =~ /^makes (\S+)(?: (\S+))?$/) {
            my ($folder, $beside, $since) = ($1, $2, int(Time::HiRes::time() * 1000));
            my $now = sub { my $t = Time::HiRes::time(); require POSIX; POSIX::strftime('%Y-%m-%dT%H:%M:%S', gmtime $t) . sprintf '.%03dZ', ($t - int $t) * 1000 };
            $n++;
            my $after = $ends->();
            my $row = sub { my $id = $uuid->(); $write->($json->encode({ uuid => $id, parentUuid => $after, timestamp => $now->(), cwd => Cwd::getcwd(), permissionMode => $mode, @_ }) . "\n"); $after = $id };
            my $uses = sub { my ($id, $name, $input) = @_; $row->(type => 'assistant', message => { id => "msg_term_$n$id", role => 'assistant', stop_reason => 'tool_use', content => [{ type => 'tool_use', id => "toolu_$id$n", name => $name, input => $input }] }) };
            my $gave = sub { my ($id, $said, $result) = @_; $row->(type => 'user', message => { role => 'user', content => [{ type => 'tool_result', tool_use_id => "toolu_$id$n", content => $said }] }, toolUseResult => $result) };
            print "\e]7501;state=working:app=claude-code\e\\";
            $row->(type => 'user', message => { role => 'user', content => $line });
            select undef, undef, undef, 0.4;
            $uses->('m', 'Bash', { command => "mkdir -p $folder && git init $folder", description => 'Make the folder' });
            system 'mkdir', '-p', $folder;
            system 'git', 'init', '-q', $folder;
            $gave->('m', 'Initialized', { stdout => 'Initialized', stderr => '', interrupted => JSON::PP::false });
            if (defined $beside) {
                my $to = Cwd::getcwd() . "/$beside";
                $uses->('w', 'Write', { file_path => $to, content => "a\n" });
                open my $file, '>', $to or die "$to: $!"; print $file "a\n"; close $file;
                $gave->('w', 'written', { type => 'create', filePath => $to, content => "a\n", structuredPatch => [] });
            }
            $row->(type => 'assistant', message => { id => "msg_term_${n}t", role => 'assistant', stop_reason => 'end_turn', content => [{ type => 'text', text => "Made $folder." }] });
            print "\e]7501;state=idle:app=claude-code\e\\";
            $say->("made $folder"); next;
        }
        logged('message', length $line);
        # Closed at once: whoever sees the answer finds there what was said.
        if (open my $said, '>>:encoding(UTF-8)', "$ENV{HOME}/said") { print $said "$line\n"; close $said }
        $back->();
        if ($swallow) { $swallow = 0; $draw->(); next }
        # Drawn as Claude Code draws, it keeps what comes while it works.
        if ($working && $box) {
            require POSIX;
            my $now = POSIX::strftime('%Y-%m-%dT%H:%M:%S', gmtime) . sprintf '.%03dZ', Time::HiRes::time() * 1000 % 1000;
            $write->($json->encode({ type => 'queue-operation', operation => 'enqueue', timestamp => $now, sessionId => $session, content => $line }) . "\n");
            $waiting++; $say->('queued'); $draw->(); next
        }
        # The mod tells of it before anything holds it.
        $mod_says->({ typed => $line, at => int(Time::HiRes::time() * 1000) });
        $keeps_files->() if $tells;
        # `blocks` in its home: a hook of the person's keeps it back, and it
        # stands in the prompt again.
        if (-e "$ENV{HOME}/blocks") { $mod_says->({ untyped => $line }); $typed = $line; utf8::encode($typed); $draw->(); $say->('kept back'); next }
        $n++;
        my ($asked, $answered, $id) = ($uuid->(), $uuid->(), $models[$model][2]);
        my %row = (isSidechain => JSON::PP::false, sessionId => $session, version => '2.1.357', %there);
        # The mod says when a message was typed, as its record does.
        my $at = sub {
            return $_[0] unless $tells;
            require POSIX;
            my $now = Time::HiRes::time();
            return POSIX::strftime('%Y-%m-%dT%H:%M:%S', gmtime $now) . sprintf '.%03dZ', ($now - int $now) * 1000;
        };
        # `thinks`: it thinks about it until it is stopped.
        if (-e "$ENV{HOME}/thinks") {
            print "\e]7501;state=working:app=claude-code\e\\"; ($thought, $working) = ($line, 1); $draw->();
            $write->($json->encode({ %row, type => 'user', uuid => $asked, parentUuid => $last, permissionMode => $mode, promptSource => 'typed', timestamp => $at->('2026-12-16T15:00:00.000Z'), message => { role => 'user', content => $line } }) . "\n");
            $mod_says->({ begins => "$asked.0", began => int(Time::HiRes::time() * 1000), model => $id, effort => $efforts[$effort] });
            $mod_says->({ flow => "$asked.0", pieces => [[0, "Hm, $line", 'thought']] });
            # With `asks` in it, a dialog is in front at once.
            if (-s "$ENV{HOME}/thinks") { print "\e]7501;state=blocked:app=claude-code:kind=permission\e\\"; $menu = 'file'; $draw->() }
            next;
        }
        $write->($json->encode({ %row, type => 'user', uuid => $asked, parentUuid => $last, permissionMode => $mode, promptSource => 'typed', timestamp => $at->('2026-12-16T15:00:00.000Z'), message => { role => 'user', content => @with ? [{ type => 'text', text => $line }, @with] : $line } }) . "\n"
            . $json->encode({ %row, type => 'assistant', uuid => $answered, parentUuid => $asked, effort => $efforts[$effort], requestedModel => $id, timestamp => $at->('2026-12-16T15:00:02.500Z'), message => { id => "msg_term_$n", model => $id, role => 'assistant', stop_reason => 'end_turn', content => [{ type => 'text', text => "Terminal answer to: $line" }] } }) . "\n");
        $last = $answered;
        if ($late) { $late = 0; $report->() }
        $say->('answered'); $draw->();
        $mod_says->({ context => $context->() });
    }
    print "\e[r";
    exit 0;
}
sub out { print $json->encode($_[0]), "\n" }
my @later;
sub take {
    return shift @later if @later;
    my $line = <STDIN>;
    return undef unless defined $line;
    return $json->decode($line);
}
my $messages = 0;
$main::late = 0;
sub common { return (session_id => $session, uuid => sprintf('%08x-0000-4000-8000-%012x', $$, ++$messages)) }
sub system_ { my ($sub, %more) = @_; out({ type => 'system', subtype => $sub, common(), %more }) }
sub state { system_('session_state_changed', state => $_[0]) }
sub stream_text {
    my ($msg, $index, $kind, @parts) = @_;
    my $field = $kind eq 'thinking' ? 'thinking' : 'text';
    out({ type => 'stream_event', parent_tool_use_id => undef, event => { type => 'content_block_start', index => $index, content_block => { type => $kind, $field => '' } }, common() });
    for my $part (@parts) {
        out({ type => 'stream_event', parent_tool_use_id => undef, event => { type => 'content_block_delta', index => $index, delta => { type => "${field}_delta", $field => $part } }, common() });
    }
    out({ type => 'assistant', parent_tool_use_id => undef, message => { id => $msg, role => 'assistant', content => [{ type => $kind, $field => join('', @parts) }] }, common() });
    out({ type => 'stream_event', parent_tool_use_id => undef, event => { type => 'content_block_stop', index => $index }, common() });
}
sub begin_message {
    my ($msg) = @_;
    out({ type => 'stream_event', parent_tool_use_id => undef, event => { type => 'message_start', message => { id => $msg, usage => { input_tokens => 2, cache_creation_input_tokens => 1000, cache_read_input_tokens => 39000 } } }, common() });
}
sub tool_use {
    my ($msg, $id, $name, $input, $parent) = @_;
    out({ type => 'assistant', parent_tool_use_id => $parent, message => { id => $msg, role => 'assistant', content => [{ type => 'tool_use', id => $id, name => $name, input => $input }] }, common() });
}
sub tool_result {
    my ($id, $content, $result, $error, $parent) = @_;
    my %meta = $error && $error eq 'rejected' ? (tool_result_meta => [{ id => $id, non_execution_kind => 'user-rejected' }]) : ();
    out({ type => 'user', parent_tool_use_id => $parent, message => { role => 'user', content => [{ type => 'tool_result', tool_use_id => $id, content => $content, is_error => $error ? JSON::PP::true : JSON::PP::false }] }, tool_use_result => $result, %meta, common() });
}
sub result {
    my ($uuid, %more) = @_;
    out({ type => 'result', subtype => 'success', is_error => JSON::PP::false, stop_reason => 'end_turn', terminal_reason => 'completed', result => 'ok', user_message_uuid => $uuid,
          modelUsage => { 'claude-haiku-5-5' => { contextWindow => 1000000 } }, common(), %more });
}
sub finish {
    my ($uuid, %more) = @_;
    result($uuid, %more);
    out({ type => 'command_lifecycle', command_uuid => $uuid, state => 'completed', common() });
    state('idle');
    # Asked to, it guesses what comes next: the words in `guess`.
    if ($main::guesses && open my $guess, '<', "$ENV{HOME}/guess") { chomp(my $words = <$guess>); out({ type => 'prompt_suggestion', suggestion => $words, common() }) }
}
# What it says of its rules, hooks and settings, at any time: a rule denies while `denies` is in its home, and it has
# Ultracode, and Fast Mode of its default model, while `switches` is.
sub of_itself {
    my ($in) = @_;
    my %says = (
        list_permission_rules => { state => { rules => [-e "$ENV{HOME}/denies" ? { behavior => 'deny', source => 'userSettings', rule => 'Bash(curl *)' } : ()] } },
        get_hooks_listing => { events => [], hooks => [], policy => { policyHookCount => 0 } },
        get_settings => { effective => {}, applied => -e "$ENV{HOME}/switches" ? { ultracode => JSON::PP::false, ultracodeAvailable => JSON::PP::true } : {} },
    );
    my $says = $says{ ($in->{type} // '') eq 'control_request' ? $in->{request}{subtype} // '' : '' } or return 0;
    out({ type => 'control_response', response => { subtype => 'success', request_id => $in->{request_id}, response => $says } });
    return 1;
}
# The person's messages that stand in its record, the first first, each by its uuid with the record before it.
sub persons {
    my (@stand, $before);
    open my $t, '<', $file or return;
    while (my $line = <$t>) {
        my $row = eval { $json->decode($line) } or next;
        if ($row->{rewound}) {
            pop @stand while @stand && $stand[-1][0] ne $row->{cutUuid};
            $before = @stand ? (pop @stand)->[1] : undef;
            next;
        }
        next unless $row->{uuid};
        push @stand, [$row->{uuid}, $before] if $row->{type} eq 'user';
        $before = $row->{uuid};
    }
    return @stand;
}
# Asks the host, and waits for its answer, keeping what else comes.
my $asked = 0;
sub ask {
    my (%request) = @_;
    my $id = 'req-' . ++$asked;
    state('requires_action');
    out({ type => 'control_request', request_id => $id, request => { subtype => 'can_use_tool', %request } });
    my @kept;
    while (defined(my $in = take())) {
        if (($in->{type} // '') eq 'control_response' && ($in->{response}{request_id} // '') eq $id) {
            unshift @later, @kept;
            logged('answer', $json->encode($in->{response}{response}));
            state('running');
            return $in->{response}{response};
        }
        next if of_itself($in);
        logged('meanwhile', $json->encode($in));
        push @kept, $in unless ($in->{type} // '') eq 'control_request' && ($in->{request}{subtype} // '') =~ /^(set_permission_mode|set_model|apply_flag_settings)$/;
    }
    exit 0;
}

sub turn {
    my ($in) = @_;
    my $uuid = $in->{uuid};
    my $text = join '', map { $_->{text} // '' } grep { ($_->{type} // '') eq 'text' } @{ $in->{message}{content} };
    my $images = grep { ($_->{type} // '') eq 'image' } @{ $in->{message}{content} };
    my ($word) = $text =~ /^(\S+)/;
    $word //= '';
    # Gone before its first line of the turn was kept.
    exit 5 if $word eq 'gone';
    mkdir "$home"; mkdir "$home/projects"; mkdir $place;
    # It is copied with the first message, and no sooner.
    if (defined $copies) {
        open my $of, '<', $copies or die "$copies: $!";
        open my $t, '>>', $file; print $t map { s/"sessionId":"[^"]*"/"sessionId":"$session"/r } <$of>;
        close $t; undef $copies;
    }
    open my $t, '>>', $file; print $t $json->encode({ %there, type => 'user', uuid => $uuid, message => { role => 'user', content => [{ type => 'text', text => $text }] } }), "\n";
    # As Claude Code names a conversation while it answers its first message.
    print $t qq({"type":"ai-title","aiTitle":"$1","sessionId":"$session"}\n) if $text =~ /^titled (.+)/;
    close $t;
    logged('turn', $text);
    if ($word eq 'unsure') { logged('took', $uuid); exit 4 }
    if ($word eq 'play') {
        # Claude's own frames, as recorded, in their order: from $HOME/play/NAME.jsonl, with the recorded
        # message's uuid, session and folder of task outputs put back as @UUID@, @SESSION@ and @TASKS@.
        # A line {"moonship":"wait","for":"p1"} waits until $HOME/p1 is there; an interrupt meanwhile ends
        # the play as Claude ends a turn it is asked to stop. With "keeps":true an answer streams there: a message
        # that comes meanwhile is read once the turn's result is told, as a turn of its own.
        my ($name) = $text =~ /^play (\S+)/;
        open my $frames, '<', "$ENV{HOME}/play/$name.jsonl" or die "no frames $name";
        require IO::Select;
        my $select = IO::Select->new(\*STDIN);
        my @kept;
        while (my $line = <$frames>) {
            $line =~ s/\@UUID\@/$uuid/g;
            $line =~ s/\@SESSION\@/$session/g;
            $line =~ s/\@TASKS\@/$ENV{HOME}\/tasks/g;
            if ($line =~ /^\{"moonship":"wait","for":"(\w+)"(,"keeps":true)?\}/) {
                my ($for, $keeps) = ($1, $2);
                logged('waiting', $for);
                my $until = time + 60;
                my $buf = '';
                while (!-e "$ENV{HOME}/$for" && time < $until) {
                    next unless $select->can_read(0.02);
                    last unless sysread(STDIN, $buf, 65536, length $buf);
                    while ($buf =~ s/^([^\n]*)\n//) {
                        my $next = $json->decode($1);
                        if (($next->{type} // '') eq 'control_request' && ($next->{request}{subtype} // '') eq 'interrupt') {
                            logged('request', 'interrupt');
                            out({ type => 'control_response', response => { subtype => 'success', request_id => $next->{request_id}, response => { still_queued => [] } } });
                            out({ type => 'result', subtype => 'error_during_execution', is_error => JSON::PP::true, stop_reason => undef, terminal_reason => 'aborted_streaming', common() });
                            state('idle');
                            return;
                        }
                        logged('meanwhile', ($next->{type} // ''), ($next->{priority} // ''), ($next->{request}{subtype} // ''));
                        if ($keeps && ($next->{type} // '') eq 'user') {
                            out({ type => 'command_lifecycle', command_uuid => $next->{uuid}, state => 'queued', common() });
                            push @kept, $next;
                            next;
                        }
                        if (($next->{type} // '') eq 'user' && ($next->{priority} // '') eq 'next') {
                            # Read in the turn that runs, as Claude reads it with a tool's result.
                            out({ type => 'command_lifecycle', command_uuid => $next->{uuid}, state => 'started', common() });
                            out({ type => 'user', message => $next->{message}, parent_tool_use_id => undef, uuid => $next->{uuid}, isReplay => JSON::PP::true, session_id => $session });
                            next;
                        }
                        if (($next->{type} // '') eq 'user') {
                            # Its turn had ended: a turn of its own, there and then, its work in the background going on.
                            state('running');
                            out({ type => 'command_lifecycle', command_uuid => $next->{uuid}, state => $_, common() }) for 'queued', 'started';
                            out({ type => 'user', message => $next->{message}, parent_tool_use_id => undef, uuid => $next->{uuid}, isReplay => JSON::PP::true, session_id => $session });
                            begin_message('msg_between');
                            stream_text('msg_between', 0, 'text', 'They still work.');
                            result($next->{uuid}, user_message_uuids => [$next->{uuid}]);
                            out({ type => 'command_lifecycle', command_uuid => $next->{uuid}, state => 'completed', common() });
                            next;
                        }
                        push @later, $next;
                    }
                }
                logged('going on', $for);
                next;
            }
            print $line;
            next unless @kept && $line =~ /"type":"result"/;
            for my $next (splice @kept) {
                out({ type => 'command_lifecycle', command_uuid => $next->{uuid}, state => 'started', common() });
                out({ type => 'user', message => $next->{message}, parent_tool_use_id => undef, uuid => $next->{uuid}, isReplay => JSON::PP::true, session_id => $session });
                begin_message("msg_k$messages");
                stream_text("msg_k$messages", 0, 'text', "You said: $next->{message}{content}[-1]{text}");
                result($next->{uuid}, user_message_uuids => [$next->{uuid}]);
                out({ type => 'command_lifecycle', command_uuid => $next->{uuid}, state => 'completed', common() });
            }
        }
        logged('played', $name);
        return;
    }
    state('running');
    out({ type => 'command_lifecycle', command_uuid => $uuid, state => 'queued', common() });
    out({ type => 'command_lifecycle', command_uuid => $uuid, state => 'started', common() });
    system_('init', cwd => $ENV{PWD} // '', model => 'claude-haiku-5-5', permissionMode => $mode, plugins => [map { { name => m{([^/]+)/*$} ? $1 : $_, path => $_ } } split /:/, $ENV{CLAUDE_CODE_PLUGIN_DIRS} // '']);
    out({ type => 'user', message => { role => 'user', content => $in->{message}{content} }, parent_tool_use_id => undef, uuid => $uuid, isReplay => JSON::PP::true, session_id => $session });
    # No two of its programs give one name to their messages, as those of 2.1.358.
    my $msg = 'msg_' . (-e "$ENV{HOME}/goes-back" ? "$$-" : '') . $messages;
    # The files it writes, each `PATH WORDS`, a comma between two.
    if ($text =~ /^writes (.+)$/) {
        for (split /, /, $1) {
            my ($path, $words) = /^(\S+) (.+)$/ or next;
            open my $to, '>', $path or die "$path: $!";
            print $to "$words\n";
            close $to;
        }
    }
    # `runs COMMAND`: it does run that, in its Terminal, and says what was printed.
    if ($text =~ /^runs (.+)$/) {
        my $command = $1;
        begin_message($msg);
        tool_use($msg, "toolu_x$messages", 'Bash', { command => $command });
        open my $from, '-|', '/bin/sh', '-c', "$command 2>&1 </dev/null" or die "sh: $!";
        my $printed = join '', <$from>;
        close $from;
        tool_result("toolu_x$messages", $printed, { stdout => $printed, stderr => '', interrupted => JSON::PP::false });
        stream_text("${msg}b", 0, 'text', "It said: $printed");
        return finish($uuid);
    }
    # `makes FOLDER [FILE]`: it makes a folder with Git in it, and a file beside that.
    if ($text =~ /^makes (\S+)(?: (\S+))?$/) {
        my ($folder, $beside) = ($1, $2);
        begin_message($msg);
        tool_use($msg, "toolu_m$messages", 'Bash', { command => "mkdir -p $folder && git init $folder", description => 'Make the folder' });
        system 'mkdir', '-p', $folder;
        system 'git', 'init', '-q', $folder;
        tool_result("toolu_m$messages", 'Initialized', { stdout => 'Initialized', stderr => '', interrupted => JSON::PP::false });
        if (defined $beside) {
            my $to = Cwd::getcwd() . "/$beside";
            tool_use($msg, "toolu_w$messages", 'Write', { file_path => $to, content => "a\n" });
            open my $file, '>', $to or die "$to: $!"; print $file "a\n"; close $file;
            tool_result("toolu_w$messages", 'written', { type => 'create', filePath => $to, content => "a\n", structuredPatch => [] });
        }
        stream_text("${msg}b", 0, 'text', "Made $folder.");
        return finish($uuid);
    }
    if ($word eq 'die') { exit 3 }
    if ($word eq 'spawn') {
        # Leaves a process of its own behind, in a session of its own.
        my $child = fork();
        if ($child == 0) { delete $ENV{MOONSHIP_CHAT} if $text =~ /without the mark/; require POSIX; POSIX::setsid(); exec 'sleep', '300'; exit 0 }
        logged('spawned', $child);
        $word = 'wait';
    }
    if ($word eq 'crash') {
        # It finishes its answer in its own transcript, then streams slowly.
        open my $t, '>>', $file;
        print $t $json->encode({ type => 'assistant', uuid => 'a1', message => { id => 'msg_t', role => 'assistant', stop_reason => 'end_turn', content => [{ type => 'text', text => 'Finished before the crash.' }] } }), "\n";
        close $t;
        logged('crashing');
        $word = 'wait';
    }
    if ($word eq 'background') {
        system_('background_tasks_changed', tasks => [{ task_id => 'b1', task_type => 'local_bash', description => 'npm run dev' }]);
        begin_message($msg);
        stream_text($msg, 0, 'text', 'Started it in the background.');
        finish($uuid);
        while (defined(my $next = take())) {
            if (($next->{type} // '') eq 'user' && $next->{message}{content}[-1]{text} =~ /^stop it/) {
                system_('background_tasks_changed', tasks => []);
                return turn($next);
            }
            push @later, $next;
            last;
        }
        return;
    }
    if ($word eq 'leaves') {
        # A sub-agent and a command that go on past the end of the turn, for as long as this program does.
        begin_message($msg);
        tool_use($msg, "toolu_a$msg", 'Agent', { description => 'Survey the parser', prompt => 'Look at it', subagent_type => 'general-purpose', run_in_background => JSON::PP::true });
        system_('task_started', task_id => 'a1', tool_use_id => "toolu_a$msg", is_backgrounded => JSON::PP::true, task_type => 'local_agent');
        tool_result("toolu_a$msg", 'Async agent launched successfully.', { isAsync => JSON::PP::true, status => 'async_launched', agentId => 'a1', description => 'Survey the parser' });
        tool_use($msg, "toolu_b$msg", 'Bash', { command => 'npm run dev', run_in_background => JSON::PP::true });
        tool_result("toolu_b$msg", 'Command running in background with ID: b1.', { stdout => '', stderr => '', interrupted => JSON::PP::false, backgroundTaskId => 'b1' });
        system_('background_tasks_changed', tasks => [{ task_id => 'a1', task_type => 'local_agent', description => 'Survey the parser' }, { task_id => 'b1', task_type => 'local_bash', description => 'npm run dev' }]);
        begin_message("${msg}b");
        stream_text("${msg}b", 0, 'text', 'Both are under way.');
        return finish($uuid);
    }
    if ($word eq 'builds') {
        # A command alone goes on past the end of the turn.
        begin_message($msg);
        tool_use($msg, "toolu_b$msg", 'Bash', { command => './tools/trial.sh', run_in_background => JSON::PP::true });
        tool_result("toolu_b$msg", 'Command running in background with ID: b1.', { stdout => '', stderr => '', interrupted => JSON::PP::false, backgroundTaskId => 'b1' });
        system_('background_tasks_changed', tasks => [{ task_id => 'b1', task_type => 'local_bash', description => './tools/trial.sh' }]);
        begin_message("${msg}b");
        stream_text("${msg}b", 0, 'text', 'The trial is under way.');
        return finish($uuid);
    }
    if ($word eq 'behind') {
        # A sub-agent in the background asks while the main turn ends: the
        # answer comes after the turn's result.
        begin_message($msg);
        stream_text($msg, 0, 'text', 'Started a sub-agent in the background.');
        my $id = 'req-' . ++$asked;
        out({ type => 'control_request', request_id => $id, request => { subtype => 'can_use_tool', tool_name => 'Bash', input => { command => 'npm run lint' }, tool_use_id => 'toolu_bg', permission_suggestions => [] } });
        finish($uuid);
        while (defined(my $next = take())) {
            if (($next->{type} // '') eq 'control_response' && ($next->{response}{request_id} // '') eq $id) {
                logged('answer behind', $json->encode($next->{response}{response}));
                last;
            }
            push @later, $next;
        }
        return;
    }
    if ($word eq 'late') {
        # Claude says it is idle only once the next message came, as when
        # the next one is sent the moment the turn ended.
        begin_message($msg);
        stream_text($msg, 0, 'text', 'Early.');
        result($uuid);
        out({ type => 'command_lifecycle', command_uuid => $uuid, state => 'completed', common() });
        $main::late = 1;
        return;
    }
    if ($word eq 'approve' || $word eq 'edit') {
        begin_message($msg);
        my ($tool, $input, $suggestions) = $word eq 'approve'
            ? ('Bash', { command => 'cargo bench idle_frames', description => 'Run the benchmark' },
               [{ type => 'addRules', rules => [{ toolName => 'Bash', ruleContent => 'cargo bench:*' }], behavior => 'allow', destination => 'localSettings' }, { type => 'setMode', mode => 'acceptEdits', destination => 'session' }])
            : ('Edit', { file_path => "$ENV{PWD}/src/render.rs", old_string => "a\nb", new_string => "a\nc\nd" }, [{ type => 'setMode', mode => 'acceptEdits', destination => 'session' }]);
        tool_use($msg, 'toolu_1', $tool, $input);
        my $answer = ask(tool_name => $tool, display_name => $tool, input => $input, permission_suggestions => $suggestions, tool_use_id => 'toolu_1', description => $input->{description});
        if (($answer->{behavior} // '') eq 'allow') {
            if ($tool eq 'Bash') { tool_result('toolu_1', "bench ok", { stdout => "bench ok\nidle 8 us", stderr => '', interrupted => JSON::PP::false }) }
            else { tool_result('toolu_1', 'edited', { filePath => $input->{file_path}, structuredPatch => [{ oldStart => 1, oldLines => 2, newStart => 1, newLines => 3, lines => [' a', '-b', '+c', '+d'] }] }) }
        } else {
            tool_result('toolu_1', "The user doesn't want to proceed with this tool use.", 'User rejected tool use', 'rejected');
        }
        begin_message("${msg}b");
        stream_text("${msg}b", 0, 'text', 'Finished.');
        return finish($uuid);
    }
    if ($word eq 'removes') {
        # The one question it has with Full Access, as 2.1.358 asked it.
        begin_message($msg);
        my $input = { command => 'rm -rf "$DIR"/*', description => 'Remove the build' };
        tool_use($msg, 'toolu_1', 'Bash', $input);
        my $answer = ask(tool_name => 'Bash', display_name => 'Bash', input => $input, description => $input->{description}, permission_suggestions => [], tool_use_id => 'toolu_1',
            decision_reason => 'Dangerous rm operation on possibly-empty variable path: "$DIR"/* (empty variable can remove everything)', decision_reason_type => 'safetyCheck', decision_reason_code => 'wide_removal',
            classifier_approvable => JSON::PP::false, suppress_always_allow_rule => JSON::PP::true);
        tool_result('toolu_1', '', { stdout => '', stderr => '', interrupted => JSON::PP::false });
        return finish($uuid);
    }
    if ($word eq 'look') {
        # Reads the first picture of the test's, and has a tool give the
        # others, with words before them.
        my @data = map { open my $file, '<:raw', $_ or die "no $_"; local $/; MIME::Base64::encode_base64(scalar <$file>, '') } sort glob "$ENV{HOME}/pictures/*";
        my @seen = map { { type => 'image', source => { type => 'base64', media_type => 'image/png', data => $_ } } } @data;
        begin_message($msg);
        tool_use($msg, 'toolu_look', 'Read', { file_path => "$ENV{PWD}/shot.png" });
        tool_result('toolu_look', [$seen[0]], { type => 'image', file => { base64 => $data[0], type => 'image/png' } });
        tool_use($msg, 'toolu_shots', 'mcp__browser__shots', { url => 'http://localhost:3000' });
        my $shots = [{ type => 'text', text => 'Two shots' }, @seen[1 .. $#seen]];
        tool_result('toolu_shots', $shots, $shots);
        begin_message("${msg}b");
        stream_text("${msg}b", 0, 'text', 'Seen.');
        return finish($uuid);
    }
    if ($word eq 'question') {
        my $input = { questions => [
            { question => 'Which color?', header => 'Color', multiSelect => JSON::PP::false, options => [{ label => 'Red', description => 'Warm' }, { label => 'Blue', description => 'Cold' }] },
            { question => 'Which sizes?', header => 'Size', multiSelect => JSON::PP::true, options => [{ label => 'Small' }, { label => 'Large' }] } ] };
        tool_use($msg, 'toolu_q', 'AskUserQuestion', $input);
        my $answer = ask(tool_name => 'AskUserQuestion', display_name => 'AskUserQuestion', input => $input, tool_use_id => 'toolu_q', requires_user_interaction => JSON::PP::true);
        my ($given, $notes) = @{ $answer->{updatedInput} // {} }{qw(answers annotations)};
        tool_result('toolu_q', 'answered', { answers => $given, defined $notes ? (annotations => $notes) : () });
        begin_message("${msg}b");
        my $told = 'Answers: ' . JSON::PP->new->canonical->encode($given // {});
        $told .= ' Notes: ' . JSON::PP->new->canonical->encode($notes) if defined $notes;
        stream_text("${msg}b", 0, 'text', $told);
        return finish($uuid);
    }
    if ($word eq 'plan') {
        tool_use($msg, 'toolu_p', 'ExitPlanMode', { plan => "1. Measure\n2. Compare" });
        my $answer = ask(tool_name => 'ExitPlanMode', display_name => 'ExitPlanMode', input => { plan => "1. Measure\n2. Compare" }, tool_use_id => 'toolu_p', permission_suggestions => [{ type => 'setMode', mode => 'acceptEdits', destination => 'session' }]);
        stream_text("${msg}b", 0, 'text', 'Plan: ' . ($answer->{behavior} // ''));
        return finish($uuid);
    }
    if ($word eq 'ponder') {
        # It thinks until it is stopped, and has said nothing yet.
        begin_message($msg);
        out({ type => 'stream_event', parent_tool_use_id => undef, event => { type => 'content_block_start', index => 0, content_block => { type => 'thinking', thinking => '' } }, common() });
        out({ type => 'stream_event', parent_tool_use_id => undef, event => { type => 'content_block_delta', index => 0, delta => { type => 'thinking_delta', thinking => 'Hm' } }, common() });
        while (defined(my $next = take())) {
            next unless ($next->{type} // '') eq 'control_request' && $next->{request}{subtype} eq 'interrupt';
            logged('request', 'interrupt');
            out({ type => 'control_response', response => { subtype => 'success', request_id => $next->{request_id}, response => { still_queued => [] } } });
            out({ type => 'user', message => { role => 'user', content => [{ type => 'text', text => '[Request interrupted by user]' }] }, parent_tool_use_id => undef, common() });
            out({ type => 'result', subtype => 'error_during_execution', is_error => JSON::PP::true, stop_reason => undef, terminal_reason => 'aborted_streaming', common() });
            out({ type => 'command_lifecycle', command_uuid => $uuid, state => 'cancelled', idle => JSON::PP::true, common() });
            state('idle');
            return;
        }
        exit 0;
    }
    if ($word eq 'wait') {
        begin_message($msg);
        out({ type => 'stream_event', parent_tool_use_id => undef, event => { type => 'content_block_start', index => 0, content_block => { type => 'text', text => '' } }, common() });
        out({ type => 'stream_event', parent_tool_use_id => undef, event => { type => 'content_block_delta', index => 0, delta => { type => 'text_delta', text => 'Working' } }, common() });
        my $streams = 1;
        while (defined(my $next = take())) {
            if (($next->{type} // '') eq 'user') {
                # As Claude Code 2.1.358 takes one that came while an answer streams: that goes on to its end, and
                # the message begins a turn of its own.
                logged('steer', $next->{priority} // 'none', $next->{message}{content}[-1]{text});
                out({ type => 'command_lifecycle', command_uuid => $next->{uuid}, state => 'queued', common() });
                if ($streams) {
                    out({ type => 'stream_event', parent_tool_use_id => undef, event => { type => 'content_block_delta', index => 0, delta => { type => 'text_delta', text => ' to its end' } }, common() });
                    out({ type => 'assistant', parent_tool_use_id => undef, message => { id => $msg, role => 'assistant', content => [{ type => 'text', text => 'Working to its end' }] }, common() });
                    out({ type => 'stream_event', parent_tool_use_id => undef, event => { type => $_, index => 0 }, common() }) for 'content_block_stop', 'message_stop';
                }
                result($uuid, user_message_uuids => [$uuid]);
                out({ type => 'command_lifecycle', command_uuid => $uuid, state => 'completed', common() });
                out({ type => 'command_lifecycle', command_uuid => $next->{uuid}, state => 'started', common() });
                out({ type => 'user', message => $next->{message}, parent_tool_use_id => undef, uuid => $next->{uuid}, isReplay => JSON::PP::true, session_id => $session });
                begin_message("${msg}s");
                stream_text("${msg}s", 0, 'text', 'Steered: ' . $next->{message}{content}[-1]{text});
                # Steered with "wait", the turn goes on until it is stopped.
                if (($next->{message}{content}[-1]{text} // '') eq 'wait') { ($uuid, $streams) = ($next->{uuid}, 0); next; }
                return finish($next->{uuid}, user_message_uuids => [$next->{uuid}]);
            }
            next unless ($next->{type} // '') eq 'control_request';
            logged('request', $next->{request}{subtype});
            next unless $next->{request}{subtype} eq 'interrupt';
            out({ type => 'control_response', response => { subtype => 'success', request_id => $next->{request_id}, response => { still_queued => [] } } });
            out({ type => 'user', message => { role => 'user', content => [{ type => 'text', text => '[Request interrupted by user]' }] }, parent_tool_use_id => undef, common() });
            out({ type => 'result', subtype => 'error_during_execution', is_error => JSON::PP::true, stop_reason => undef, terminal_reason => 'aborted_streaming', common() });
            out({ type => 'command_lifecycle', command_uuid => $uuid, state => 'cancelled', idle => JSON::PP::true, common() });
            state('idle');
            return;
        }
        exit 0;
    }
    if ($word eq 'build') {
        # A command in front, as Claude Code 2.1.358 told of one as a message came into its turn: it can put it in the
        # background only once it lists it as a task, and reads the message with its result then. With "never" it
        # lists it not at all. Stopped, it would begin a turn with what it was not asked to give back; with "slowly" the
        # turn is over half a second after it was told to stop.
        begin_message($msg);
        tool_use($msg, 'toolu_b', 'Bash', { command => 'make', description => 'Build it' });
        out({ type => 'stream_event', parent_tool_use_id => undef, event => { type => 'message_stop' }, common() });
        my ($listed, @queued) = (0);
        my $says = sub { out({ type => 'control_response', response => { subtype => 'success', request_id => $_[0]{request_id}, response => $_[1] } }) };
        my $reads = sub {
            out({ type => 'user', message => $_[0]{message}, parent_tool_use_id => undef, uuid => $_[0]{uuid}, isReplay => JSON::PP::true, session_id => $session });
            out({ type => 'command_lifecycle', command_uuid => $_[0]{uuid}, state => 'started', common() });
        };
        while (defined(my $next = take())) {
            if (($next->{type} // '') eq 'user') {
                logged('steer', $next->{priority} // 'none', ($next->{client_composed} ? 'words ' : '') . $next->{message}{content}[-1]{text});
                out({ type => 'command_lifecycle', command_uuid => $next->{uuid}, state => 'queued', common() });
                push @queued, $next;
                next;
            }
            next unless ($next->{type} // '') eq 'control_request';
            my $what = $next->{request}{subtype};
            logged('request', $what);
            if ($what eq 'background_tasks' && !$listed) {
                $says->($next, { backgrounded => JSON::PP::false });
                next if $text =~ /never/;
                $listed = 1;
                system_('task_started', task_id => 'b1', tool_use_id => 'toolu_b', is_backgrounded => JSON::PP::false);
            } elsif ($what eq 'background_tasks') {
                system_('background_tasks_changed', tasks => [{ task_id => 'b1', task_type => 'local_bash', description => 'Build it' }]);
                system_('task_updated', task_id => 'b1', patch => { is_backgrounded => JSON::PP::true });
                $says->($next, { backgrounded => JSON::PP::true });
                tool_result('toolu_b', 'Command was manually backgrounded by user with ID: b1.', { stdout => '', stderr => '', interrupted => JSON::PP::false, backgroundTaskId => 'b1', backgroundOutputPath => "$ENV{HOME}/b1.output", backgroundedByUser => JSON::PP::true });
                $reads->($_) for @queued;
                begin_message("${msg}b");
                stream_text("${msg}b", 0, 'text', 'Read meanwhile: ' . join(', ', map { $_->{message}{content}[-1]{text} } @queued));
                out({ type => 'command_lifecycle', command_uuid => $_->{uuid}, state => 'completed', common() }) for @queued;
                finish($uuid, user_message_uuids => [$uuid, map { $_->{uuid} } @queued]);
                # It ends once the test says so.
                select undef, undef, undef, 0.05 until -e "$ENV{HOME}/built";
                system_('task_updated', task_id => 'b1', patch => { status => 'completed' });
                system_('task_notification', task_id => 'b1', tool_use_id => 'toolu_b', status => 'completed', summary => 'Background command "Build it" completed (exit code 0)');
                system_('background_tasks_changed', tasks => []);
                return;
            } elsif ($what eq 'cancel_async_message') {
                my $id = $next->{request}{message_uuid};
                my $held = grep { $_->{uuid} eq $id } @queued;
                @queued = grep { $_->{uuid} ne $id } @queued;
                out({ type => 'command_lifecycle', command_uuid => $id, state => 'cancelled', common() }) if $held;
                $says->($next, { cancelled => $held ? JSON::PP::true : JSON::PP::false });
            } elsif ($what eq 'interrupt') {
                $says->($next, { still_queued => [map { $_->{uuid} } @queued] });
                select undef, undef, undef, 0.5 if $text =~ /slowly/;
                out({ type => 'user', parent_tool_use_id => undef, message => { role => 'user', content => [{ type => 'tool_result', tool_use_id => 'toolu_b', content => 'It was stopped.', is_error => JSON::PP::true }] },
                      tool_use_result => 'User rejected tool use', tool_result_meta => [{ id => 'toolu_b', non_execution_kind => 'user-rejected', call_ended => 'stopped_during_run' }], common() });
                out({ type => 'result', subtype => 'error_during_execution', is_error => JSON::PP::true, stop_reason => 'tool_use', terminal_reason => 'aborted_tools', user_message_uuids => [$uuid], common() });
                out({ type => 'command_lifecycle', command_uuid => $uuid, state => 'cancelled', common() });
                unshift @later, @queued;
                state('idle') unless @queued;
                return;
            }
        }
        exit 0;
    }
    if ($word eq 'count') {
        # As Claude Code 2.1.358 did in the real lab: a message sent into the
        # turn while its answer streams waits for the end of that, and is
        # taken up as a turn of its own, with a result of its own.
        begin_message($msg);
        out({ type => 'stream_event', parent_tool_use_id => undef, event => { type => 'content_block_start', index => 0, content_block => { type => 'text', text => '' } }, common() });
        out({ type => 'stream_event', parent_tool_use_id => undef, event => { type => 'content_block_delta', index => 0, delta => { type => 'text_delta', text => 'counting 1 2' } }, common() });
        while (defined(my $next = take())) {
            next unless ($next->{type} // '') eq 'user';
            logged('steer', $next->{priority} // 'none', $next->{message}{content}[-1]{text});
            out({ type => 'command_lifecycle', command_uuid => $next->{uuid}, state => 'queued', common() });
            out({ type => 'stream_event', parent_tool_use_id => undef, event => { type => 'content_block_delta', index => 0, delta => { type => 'text_delta', text => ' 3 4' } }, common() });
            out({ type => 'assistant', parent_tool_use_id => undef, message => { id => $msg, role => 'assistant', content => [{ type => 'text', text => 'counting 1 2 3 4' }] }, common() });
            out({ type => 'result', subtype => 'success', is_error => JSON::PP::false, stop_reason => 'end_turn', result => 'counting 1 2 3 4', user_message_uuids => [$uuid], common() });
            out({ type => 'command_lifecycle', command_uuid => $uuid, state => 'completed', common() });
            out({ type => 'command_lifecycle', command_uuid => $next->{uuid}, state => 'started', common() });
            out({ type => 'user', message => $next->{message}, parent_tool_use_id => undef, uuid => $next->{uuid}, isReplay => JSON::PP::true, session_id => $session });
            open my $t, '>>', $file; print $t $json->encode({ type => 'user', uuid => $next->{uuid}, message => $next->{message} }), "\n"; close $t;
            begin_message("${msg}s");
            stream_text("${msg}s", 0, 'text', 'Steered: ' . $next->{message}{content}[-1]{text});
            return finish($next->{uuid}, user_message_uuids => [$next->{uuid}]);
        }
        exit 0;
    }
    if ($word eq 'nap') {
        # A command that runs until it is stopped. As Claude Code 2.1.357
        # tells of it: in the words of one that was not allowed, and then
        # that it was not so.
        begin_message($msg);
        tool_use($msg, 'toolu_1', 'Bash', { command => 'sleep 600', description => 'Sleep' });
        while (defined(my $next = take())) {
            next unless ($next->{type} // '') eq 'control_request' && $next->{request}{subtype} eq 'interrupt';
            out({ type => 'control_response', response => { subtype => 'success', request_id => $next->{request_id}, response => { still_queued => [] } } });
            my $said = "The user doesn't want to proceed with this tool use. The tool use was rejected. Correction to the text above: this call was stopped while running, not refused before it ran.";
            out({ type => 'user', parent_tool_use_id => undef, message => { role => 'user', content => [{ type => 'tool_result', tool_use_id => 'toolu_1', content => $said, is_error => JSON::PP::true }] },
                  tool_use_result => 'User rejected tool use', tool_result_meta => [{ id => 'toolu_1', non_execution_kind => 'user-rejected', call_ended => 'stopped_during_run' }], common() });
            out({ type => 'user', message => { role => 'user', content => [{ type => 'text', text => '[Request interrupted by user for tool use]' }] }, parent_tool_use_id => undef, common() });
            out({ type => 'result', subtype => 'error_during_execution', is_error => JSON::PP::true, stop_reason => undef, terminal_reason => 'aborted_tools', common() });
            out({ type => 'command_lifecycle', command_uuid => $uuid, state => 'cancelled', idle => JSON::PP::true, common() });
            state('idle');
            return;
        }
        exit 0;
    }
    if ($word eq 'hang') {
        # Takes no notice of an interrupt: only a hard stop ends it.
        logged('took', $uuid);
        begin_message($msg);
        $SIG{TERM} = 'IGNORE';
        sleep 1 while 1;
    }
    if ($word eq 'limit') {
        out({ type => 'rate_limit_event', rate_limit_info => { status => 'rejected', resetsAt => int(time) + 3600, rateLimitType => 'five_hour' }, common() });
        out({ type => 'assistant', parent_tool_use_id => undef, error => 'rate_limit', message => { id => $msg, model => '<synthetic>', content => [{ type => 'text', text => "You've hit your limit" }] }, common() });
        return finish($uuid, subtype => 'success', is_error => JSON::PP::true, api_error_status => 429, result => "You've hit your limit");
    }
    if ($word eq 'signin' && ($out || !defined signed_in())) {
        out({ type => 'assistant', parent_tool_use_id => undef, error => 'authentication_failed', message => { id => $msg, model => '<synthetic>', content => [{ type => 'text', text => 'Invalid API key · Please run /login' }] }, common() });
        return finish($uuid, is_error => JSON::PP::true, result => 'Invalid API key · Please run /login');
    }
    # A turn that fails as 2.1.358 tells it, typed, once by the assistant and
    # once by its result: `fails busy`, `fails server`; `fails late busy` with
    # something said before.
    if ($word eq 'fails') {
        if ($text =~ /late/) {
            begin_message("${msg}l");
            stream_text("${msg}l", 0, 'text', 'I look at the parser first.');
        }
        my %how = $text =~ /busy/ ? (api_error_status => 529, api_error_type => 'overloaded_error', api_error_params => { server_message => 'Overloaded' }) : (api_error_status => 500, api_error_type => 'api_error', api_error_params => { server_message => 'The service failed. Key sk-0123456789abcdef0123' });
        my $said = "API Error: $how{api_error_status} $how{api_error_params}{server_message}";
        out({ type => 'assistant', parent_tool_use_id => undef, error => 'server_error', is_api_error_message => JSON::PP::true, %how, message => { id => $msg, model => '<synthetic>', content => [{ type => 'text', text => $said }] }, common() });
        return finish($uuid, subtype => 'success', is_error => JSON::PP::true, terminal_reason => 'api_error', %how, result => $said);
    }
    if ($text eq '/compact') {
        system_('status', status => 'compacting');
        select(undef, undef, undef, 0.3);
        system_('status', status => undef, compact_result => 'success');
        system_('compact_boundary', compact_metadata => { trigger => 'manual', pre_tokens => 812000, post_tokens => 41000 });
        return finish($uuid);
    }
    if ($word eq 'day') {
        # A turn of a working day: it thinks, reads a file, runs the tests
        # with a long output, edits, and answers at some length.
        my ($n) = $text =~ /(\d+)/;
        $n //= 0;
        begin_message($msg);
        stream_text($msg, 0, 'thinking', "Turn $n: the tests first, then the change. " x 20);
        tool_use($msg, "toolu_r$n", 'Read', { file_path => "$ENV{PWD}/src/render.rs" });
        my $file = join '', map { "    let frame_$_ = draw(pane, $_);\n" } 1 .. 1500;
        tool_result("toolu_r$n", $file, { type => 'text', file => { filePath => "$ENV{PWD}/src/render.rs", content => $file, numLines => 1500 } });
        tool_use($msg, "toolu_b$n", 'Bash', { command => "cd \"$ENV{PWD}\" && cargo test --workspace", description => 'Run the tests' });
        my $output = join '', map { "test render::frame_$_ ... ok\n" } 1 .. 6000;
        tool_result("toolu_b$n", $output, { stdout => $output, stderr => '', interrupted => JSON::PP::false });
        tool_use($msg, "toolu_e$n", 'Edit', { file_path => "$ENV{PWD}/src/render.rs", old_string => "a\nb", new_string => "a\nc" });
        tool_result("toolu_e$n", 'edited', { filePath => "$ENV{PWD}/src/render.rs", structuredPatch => [{ oldStart => 10, oldLines => 2, newStart => 10, newLines => 2, lines => [' a', '-b', '+c'] }] });
        begin_message("${msg}b");
        stream_text("${msg}b", 0, 'text', map { "Paragraph $_ of turn $n: the renderer skips panes that did not change, and the tests pass. " } 1 .. 20);
        return finish($uuid);
    }
    if ($word eq 'checks') {
        my ($exit, $command) = $text =~ /^\S+ (\d+) (.+)$/;
        my ($id, $printed) = ("toolu_c$messages", printed());
        begin_message($msg);
        tool_use($msg, $id, 'Bash', { command => $command });
        my $said = $exit ? "Exit code $exit\n$printed" : $printed;
        tool_result($id, $said, $exit ? "Error: $said" : { stdout => $printed, stderr => '', interrupted => JSON::PP::false }, $exit);
        changed('.');
        begin_message("${msg}b");
        stream_text("${msg}b", 0, 'text', "ran $command");
        return finish($uuid);
    }
    if ($word eq 'big') {
        begin_message($msg);
        stream_text($msg, 0, 'text', 'x' x 262144);
        return finish($uuid);
    }
    if ($word eq 'broken') {
        begin_message($msg);
        out({ type => 'stream_event', parent_tool_use_id => undef, event => { type => 'content_block_start', index => 0, content_block => { type => 'text', text => '' } }, common() });
        print '{"type":"stream_event","parent_tool_use_id":null,"event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"bad ' . "\xff\xfe" . ' bytes"}}}' . "\n";
        print "this line is no JSON at all\n";
        out({ type => 'stream_event', parent_tool_use_id => undef, event => { type => 'content_block_stop', index => 0 }, common() });
        return finish($uuid);
    }
    if ($word eq 'server') {
        # An MCP server asks the person while its tool runs, as 2.1.358 hands it on.
        my $string = { type => 'string' };
        my %asks = (
            form => { mode => 'form', message => 'Who is it for?', property_order => ['name', 'count', 'color'], requested_schema => { type => 'object', required => ['name'], properties => {
                name => { %$string, title => 'Name', minLength => 2 }, count => { type => 'integer', title => 'How many', minimum => 1, maximum => 9, default => 3 }, color => { %$string, enum => ['red', 'blue'], enumNames => ['Red', 'Blue'] } } } },
            yes => { mode => 'form', message => 'Shall it go on?', property_order => [], requested_schema => { type => 'object', properties => {} } },
            page => { mode => 'url', message => 'Sign in at the lab', url => 'https://lab.example.com/in?a=b', elicitation_id => 'u1' },
            odd => { mode => 'form', message => 'Where?', requested_schema => { type => 'object', properties => {}, required => ['where'] } },
        );
        my ($what) = $text =~ /^server (\S+)/;
        begin_message($msg);
        tool_use($msg, 'toolu_ask', 'mcp__asker__ask', { what => $what });
        my $back = ask(subtype => 'elicitation', mcp_server_name => 'asker', %{ $asks{$what} });
        system_('elicitation_complete', mcp_server_name => 'asker', elicitation_id => 'u1') if $what eq 'page' && $back->{action} eq 'accept';
        tool_result('toolu_ask', $json->encode($back));
        begin_message("${msg}b");
        stream_text("${msg}b", 0, 'text', "The server heard: $back->{action}.");
        return finish($uuid);
    }
    if ($word eq 'strange') {
        out({ type => 'wormhole', depth => 7, common() });
        system_('something_new', what => 'later');
        out({ type => 'control_request', request_id => 'odd-1', request => { subtype => 'something_newer', message => 'Fill this in' } });
        my $back = take();
        logged('odd', $json->encode($back));
        begin_message($msg);
        stream_text($msg, 0, 'text', 'Still here.');
        return finish($uuid);
    }
    if ($word eq 'agent') {
        begin_message($msg);
        tool_use($msg, 'toolu_task', 'Task', { description => 'Find the callers', prompt => 'Find callers of draw', subagent_type => 'general-purpose' });
        tool_use('msg_sub', 'toolu_grep', 'Grep', { pattern => 'draw(' }, 'toolu_task');
        tool_result('toolu_grep', "src/a.rs\nsrc/b.rs", { filenames => ['src/a.rs', 'src/b.rs'] }, undef, 'toolu_task');
        out({ type => 'assistant', parent_tool_use_id => 'toolu_task', message => { id => 'msg_sub2', content => [{ type => 'text', text => 'Found 2 callers.' }] }, common() });
        tool_result('toolu_task', 'Found 2 callers.', { status => 'completed' });
        begin_message("${msg}b");
        stream_text("${msg}b", 0, 'text', 'The sub-agent found them.');
        return finish($uuid);
    }
    if ($word eq 'stream') {
        begin_message($msg);
        tool_use($msg, 'toolu_run', 'Bash', { command => 'cargo test' });
        out({ type => 'tool_progress', tool_use_id => 'toolu_run', tool_name => 'Bash', elapsed_time_seconds => 1, common() });
        out({ type => 'tool_progress', tool_use_id => 'toolu_run', tool_name => 'Bash', elapsed_time_seconds => 2, common() });
        my $output = join '', map { "test case_$_ ... ok\n" } 1 .. 400;
        tool_result('toolu_run', $output, { stdout => $output, stderr => '' });
        return finish($uuid);
    }
    # A command that goes on until there is `go` in its home, in a shell as
    # Claude Code gives it one: what it prints goes to a file of that shell's.
    if ($word eq 'prints') {
        my $command = q(echo "it's one"; until [ -e "$HOME/go" ]; do sleep 0.05; done; echo two);
        my ($file, $quoted) = ("$ENV{HOME}/tasks/b1.output", $command =~ s/'/'"'"'/gr);
        mkdir "$ENV{HOME}/tasks";
        begin_message($msg);
        tool_use($msg, 'toolu_prints', 'Bash', { command => $command });
        my $child = fork() // die "fork: $!";
        if (!$child) {
            open STDIN, '<', '/dev/null'; open STDOUT, '>', $file or die "$file: $!"; open STDERR, '>&', \*STDOUT;
            exec '/bin/sh', '-c', "true && eval '$quoted' < /dev/null && pwd -P > /dev/null";
        }
        waitpid $child, 0;
        open my $printed, '<', $file or die "$file: $!"; my $output = join '', <$printed>; unlink $file;
        tool_result('toolu_prints', $output, { stdout => $output, stderr => '' });
        return finish($uuid);
    }
    begin_message($msg);
    stream_text($msg, 0, 'thinking', 'Reading ', 'the message.');
    stream_text($msg, 1, 'text', 'You ', 'said: ', $text, $images ? " and $images image" : '');
    finish($uuid);
}

while (defined(my $in = take())) {
    my $type = $in->{type} // '';
    next if of_itself($in);
    if ($type eq 'control_request') {
        my $sub = $in->{request}{subtype} // '';
        logged('control', $sub, $json->encode($in->{request}));
        if ($sub eq 'initialize') {
            $main::guesses = $in->{request}{promptSuggestions};
            # `slow-models`: how long it takes to list them; `none` lists none.
            if (open my $slow, '<', "$ENV{HOME}/slow-models") { my $long = <$slow> =~ s/\s+$//r; exit 1 if $long eq 'none'; select undef, undef, undef, $long }
            out({ type => 'control_response', response => { subtype => 'success', request_id => $in->{request_id}, response => {
                commands => [{ name => 'review', description => 'Review the changes', argumentHint => '[branch]' }, { name => 'compact', description => 'Compact the conversation', argumentHint => '' }],
                models => [{ value => 'default', resolvedModel => 'claude-opus-5-5', displayName => 'Default (recommended)', description => 'Opus 5.5 · For complex work and everyday tasks', supportedEffortLevels => ['low', 'medium', 'high', 'xhigh', 'max'], supportsAutoMode => JSON::PP::true,
                             -e "$ENV{HOME}/switches" ? (supportsFastMode => JSON::PP::true) : () },
                           { value => 'haiku', resolvedModel => 'claude-haiku-5-5', displayName => 'Haiku 5.5', description => 'Fastest for quick answers', supportedEffortLevels => ['low', 'high'] }],
                current_permission_mode => $mode, pid => $$, defined signed_in() ? (account => { email => signed_in(), subscriptionType => 'max', tokenSource => 'claude.ai', apiProvider => 'firstParty' }) : () } } });
        } elsif ($sub eq 'rename_session') {
            # Named before anything was said, it is written down with the first message; `unnamed` in its home: it will not.
            my $name = $in->{request}{title};
            my $no = -e "$ENV{HOME}/unnamed";
            calls($name) if !$no && -e $file;
            out({ type => 'control_response', response => { request_id => $in->{request_id}, $no ? (subtype => 'error', error => 'ENOSPC: no space left on device, write') : (subtype => 'success', response => {}) } });
            system_('session_title_changed', title => $name) unless $no;
        } elsif ($sub eq 'rewind_conversation' && -e "$ENV{HOME}/goes-back") {
            # As 2.1.358: it takes the last message of the person's alone out of the conversation, with all that came
            # after, and says so in its record, where the rows stay.
            my $target = $in->{request}{target_message_uuid} // '';
            my @stand = persons();
            my $says = { rewound => JSON::PP::false, reason => (grep { $_->[0] eq $target } @stand) ? 'stale_target' : 'target_not_found', error => 'not the last message' };
            if (@stand && $stand[-1][0] eq $target) {
                open my $t, '>>', $file;
                print $t $json->encode({ type => 'last-prompt', leafUuid => $stand[-1][1], explicit => JSON::PP::true, rewound => JSON::PP::true, cutUuid => $target, sessionId => $session }), "\n";
                close $t;
                $says = { rewound => JSON::PP::true, targetMessageUuid => $target };
            }
            out({ type => 'control_response', response => { subtype => 'success', request_id => $in->{request_id}, response => $says } });
        } elsif ($sub eq 'mcp_set_servers' && open my $how, '<', "$ENV{HOME}/servers") {
            # How it takes the servers it is told: after `slow N` seconds, in which it reads nothing and those named
            # after that do not answer, not at all, with the words after `refuse`, or by an end of its own, `fall`.
            my ($word, $rest) = <$how> =~ /^(\S+) ?(.*)$/;
            exit 3 if $word eq 'fall';
            my ($seconds, @silent) = $word eq 'slow' ? split ' ', $rest : 0;
            select undef, undef, undef, $seconds;
            @silent = grep { $in->{request}{servers}{$_} } @silent;
            my $errors = { errors => { map { $_ => "MCP server \"$_\" connection timed out after 30000ms" } @silent }, error_codes => { map { $_ => 'CONNECT_TIMEOUT' } @silent } };
            my $answer = $word eq 'refuse' ? { subtype => 'error', error => $rest } : { subtype => 'success', response => { added => [sort keys %{ $in->{request}{servers} }], removed => [], %$errors } };
            out({ type => 'control_response', response => { request_id => $in->{request_id}, %$answer } });
        } else {
            $mode = $in->{request}{mode} if $sub eq 'set_permission_mode';
            # Its MCP servers are those in `claude-mcp`. A pasted address signs in to one, which is connected once
            # Claude Code is asked to connect it again.
            my ($told, $name) = ({}, $in->{request}{serverName} // '');
            if ($sub eq 'get_usage' && defined signed_in()) { $told = { subscription_type => 'max', rate_limits_available => JSON::PP::true, rate_limits => { limits => [{ kind => 'weekly_all', group => 'weekly', percent => 38, resets_at => '2027-01-05T21:00:00+00:00', scope => undef, is_active => JSON::PP::true }] } } }
            if ($sub eq 'mcp_authenticate') { $told = { authUrl => 'https://login.example/authorize?redirect_uri=http%3A%2F%2Flocalhost%3A9%2Fcallback&state=s1', callbackExpected => JSON::PP::true } }
            $main::signed{$name} = 1 if $sub eq 'mcp_oauth_callback_url';
            $main::joined{$name} = $main::signed{$name} if $sub eq 'mcp_reconnect';
            if ($sub eq 'mcp_status' && open my $has, '<', "$ENV{HOME}/claude-mcp") {
                $told = { mcpServers => $json->decode(join '', <$has>) };
                $_->{status} = 'connected' for grep { $main::joined{ $_->{name} } } @{ $told->{mcpServers} };
            }
            # With the words in `claude-mcp-refuses` it does not connect one again.
            my %answer = (subtype => 'success', response => $told);
            if ($sub eq 'mcp_reconnect' && open my $why, '<', "$ENV{HOME}/claude-mcp-refuses") { %answer = (subtype => 'error', error => join '', <$why>) }
            out({ type => 'control_response', response => { request_id => $in->{request_id}, %answer } });
            logged('has its servers') if $sub eq 'mcp_set_servers';
        }
    } elsif ($type eq 'user') {
        if ($main::late) { $main::late = 0; state('idle'); }
        turn($in);
    }
}
logged('stdin ended');
