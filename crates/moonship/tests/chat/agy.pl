#!/usr/bin/perl
# A stand-in for the `agy` a person runs in a Terminal: in the Terminal its own keys, words and reports; for
# whoever joins, the server in its own program, Connect over HTTP on this computer, as Antigravity 1.5.32
# answered in the lab. Which conversation it shows only the lock it holds open says. What a message begins
# with says what it does; lines that begin with a slash drive the stand-in itself.
use strict;
use warnings;
use Cwd ();
use IO::Select;
use IO::Socket::INET;
use JSON::PP;
use POSIX ();
use Time::HiRes;
$| = 1;
$SIG{PIPE} = 'IGNORE';
my $json = JSON::PP->new->canonical->utf8;
my ($yes, $no) = (JSON::PP::true, JSON::PP::false);
sub logged { open my $log, '>>', "$ENV{HOME}/agy.log" or return; print $log "@_\n"; close $log }
logged('argv', @ARGV);
my $data = "$ENV{HOME}/.gemini/antigravity-cli";
my $pass = "pass-$$";
my ($count, @later, @clients, %talks, $shown, $lock, $listener, %always) = (0);
my ($typed, $odd, $here) = ('', 0, Cwd::getcwd());
# Its mode, and whether it draws its field.
my ($mode, $draws) = ('', 0);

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
# A message `checks EXIT LINE` has a stand-in tell of a command it does not run: it printed what `printed` in its
# home holds, and while `changes` is there a file of its folder changes after it.
sub output { open my $from, '<', "$ENV{HOME}/printed" or return "done\n"; local $/; return scalar <$from> }
sub changed { my ($folder) = @_; return unless -e "$ENV{HOME}/changes"; select undef, undef, undef, 0.05; open my $to, '>', "$folder/later.txt" or die "later.txt: $!"; print $to Time::HiRes::time(), "\n"; close $to }
sub after { push @later, [Time::HiRes::time() + $_[0], $_[1]]; @later = sort { $a->[0] <=> $b->[0] } @later }
sub uuid { sprintf '%08x-cf0b-4478-8915-f9407702%04x', $$, ++$count }
sub stamp { my $t = Time::HiRes::time(); return POSIX::strftime('%Y-%m-%dT%H:%M:%S', gmtime $t) . sprintf '.%06dZ', ($t - int $t) * 1e6 }
sub printed { my ($text) = @_; $text =~ s/\n/\r\n/g; print "$text\r\n" }
sub status { print "\e]7501;state=$_[0]:app=antigravity\e\\" }

# The conversations: the one shown is whose lock is held; a file keeps each for another day.
sub begun { my ($id, %more) = @_; return $talks{$id} = { id => $id, n => ++$count, line => uuid(), steps => [], waits => [], open => {}, %more } }
sub kept { my ($t) = @_; return if $t->{of}; mkdir "$data/conversations"; open my $file, '>', "$data/conversations/$t->{id}.json" or die; print $file $json->encode($t->{steps}); close $file }
sub shows {
    my ($id) = @_;
    close $lock if $lock;
    $lock = undef;
    $shown = $talks{$id} // begun($id);
    if (!@{ $shown->{steps} } && open my $file, '<', "$data/conversations/$id.json") { local $/; $shown->{steps} = $json->decode(<$file>) }
    open $lock, '>', "$data/presence/$id.lock" or die "no lock: $!";
}

# The server's side.
sub put { my ($client, $bytes) = @_; my $sock = $client->{sock}; $sock->blocking(1); while (length $bytes) { my $n = syswrite $sock, $bytes; last unless $n; substr $bytes, 0, $n, '' } $sock->blocking(0) }
sub chunk { my ($client, $flag, $answer) = @_; my $text = $json->encode($answer); $text = pack('CN', $flag, length $text) . $text; put($client, sprintf("%x\r\n", length $text) . "$text\r\n") }
sub over { my ($client) = @_; close $client->{sock}; @clients = grep { $_ != $client } @clients }
sub reply { my ($client, $code, $answer) = @_; my $text = $json->encode($answer); put($client, "HTTP/1.1 $code Said\r\nContent-Type: application/json\r\nContent-Length: " . length($text) . "\r\n\r\n$text"); over($client) }
sub refused { reply($_[0], 500, { code => 'unknown', message => "$_[1] (error ID: 966827d4)" }) }
sub told {
    my ($t, $bounds) = @_;
    my $last = @{ $t->{steps} };
    my ($from, $to) = @$bounds{qw(startIndex endIndexExclusive)};
    $from = !defined $from ? 0 : $from < 0 ? ($last + $from < 0 ? 0 : $last + $from) : $from;
    $to = !defined $to || $to > $last ? $last : $to;
    return places($t, $from .. $to - 1);
}
sub places {
    my ($t, @places) = @_;
    my $busy = $t->{run} || %{ $t->{open} } || grep { ($_->{of} // '') eq $t->{id} && $_->{run} } values %talks;
    return {
        conversationId => $t->{id}, trajectoryId => $t->{line}, status => 'CASCADE_RUN_STATUS_' . ($t->{run} ? 'RUNNING' : 'IDLE'), $busy ? () : (fullyIdle => $yes),
        $odd ? () : (mainTrajectoryUpdate => { stepsUpdate => { indices => \@places, steps => [map { $t->{steps}[$_] } @places], totalLength => 0 + @{ $t->{steps} } } }),
        contextWindowUsage => { estimatedTokensUsed => 1234, maxContextTokens => 512000 },
    };
}
sub tells { my ($t, $update) = @_; chunk($_, 0, { update => $update }) for grep { ($_->{hears} // '') eq $t->{id} } @clients }

sub step {
    my ($t, $kind, $state, %body) = @_;
    my $tool = delete $body{tool};
    my $step = { type => "CORTEX_STEP_TYPE_$kind", status => "CORTEX_STEP_STATUS_$state", metadata => { createdAt => stamp(), startedAt => stamp(), executionId => $t->{run} // '', generatorModel => 'MODEL_PLACEHOLDER_M1', $tool ? (toolCall => { name => $tool->[0], argumentsJson => $json->encode($tool->[1]) }) : () }, %body };
    push @{ $t->{steps} }, $step;
    $step->{metadata}{completedAt} = stamp() if $state eq 'DONE';
    tells($t, places($t, $#{ $t->{steps} }));
    return $#{ $t->{steps} };
}
sub now {
    my ($t, $n, $state, %body) = @_;
    my $step = $t->{steps}[$n] or return;
    $step->{status} = "CORTEX_STEP_STATUS_$state";
    $step->{metadata}{completedAt} = stamp() if $state =~ /^(DONE|ERROR|CANCELED)$/;
    while (my ($key, $value) = each %body) { if (defined $value) { $step->{$key} = $value } else { delete $step->{$key} } }
    tells($t, places($t, $n));
}
sub person { my ($t, $said) = @_; my $words = join '', map { $_->{text} // "/$_->{item}{slashCommand}{info}{name}" } @{ $said->{items} }; step($t, 'USER_INPUT', 'DONE', userInput => { items => $said->{items}, userResponse => $words, clientMessageId => $said->{id}, media => $said->{media} // [] }); printed("> $words") if $t == $shown; return $words }
sub says { my ($t, $text) = @_; my $words = ''; my $n = step($t, 'PLANNER_RESPONSE', 'GENERATING', plannerResponse => {}); for (split /(?<= )/, $text) { $words .= $_; now($t, $n, 'GENERATING', plannerResponse => { response => $words, modifiedResponse => $words }) } now($t, $n, 'DONE'); printed("• $text") if $t == $shown }
sub ended {
    my ($t, $how) = @_;
    my $run = delete $t->{run} or return;
    tells($t, { %{ places($t) }, executorMetadata => { terminationReason => "EXECUTOR_TERMINATION_REASON_$how", executionId => $run, lastStepIdx => $#{ $t->{steps} } } });
    kept($t);
    status('done') if $t == $shown;
    # What waits goes on by itself, but not after a stop.
    return runs($t) if @{ $t->{waits} } && $how ne 'USER_CANCELED';
    if ($t->{of} && $how ne 'USER_CANCELED') {
        my $parent = $talks{ $t->{of} };
        $parent->{run} //= uuid();
        step($parent, 'SYSTEM_MESSAGE', 'DONE', systemMessage => { eventType => 'agent_message', renderInfo => { title => "Message from $t->{role} (self)" }, agentMessage => { sender => $t->{id}, content => 'It is done.' } });
        says($parent, 'The sub-agent is done.');
        ended($parent, 'NO_TOOL_CALL');
    }
}
# What is said begins a run, or is read in the one that goes on at its next step.
sub said {
    my ($t, $said) = @_;
    if (!$t) { shows(uuid()); $t = $shown }
    push @{ $t->{waits} }, $said;
    runs($t) if !$t->{run};
}
sub runs { my ($t) = @_; @$t{qw(run began)} = (uuid(), int(Time::HiRes::time() * 1000)); tells($t, places($t)); status('working') if $t == $shown; reads($t) }
sub reads {
    my ($t) = @_;
    my $run = $t->{run};
    my $words;
    $words = person($t, $_) for splice @{ $t->{waits} };
    after(0.02, sub { acts($t, $words) if ($t->{run} // '') eq $run });
}
sub ends { my ($t, $text) = @_; says($t, $text) if defined $text; return reads($t) if @{ $t->{waits} }; ended($t, 'NO_TOOL_CALL') }

# What it asks: the first answer counts, from a client or from its own keys.
sub asks { my ($t, $n, $words, $asks, $then) = @_; $t->{open}{$n} = { asks => $asks, then => $then, t => $t, n => $n }; now($t, $n, 'WAITING', requestedInteraction => $asks); printed($words); status('blocked:kind=permission') }
sub answered {
    my ($t, $n, $answer, $by) = @_;
    my $ask = delete $t->{open}{$n} or return 0;
    logged('answer', $by, $json->encode($answer));
    printed($by eq 'chat' ? 'Answered from another device.' : 'answered');
    my $done = [@{ $t->{steps}[$n]{completedInteractions} // [] }, { request => $ask->{asks}, response => { trajectoryId => $t->{line}, stepIndex => $n, %$answer } }];
    now($t, $n, 'RUNNING', requestedInteraction => undef, completedInteractions => $done);
    status('working');
    $ask->{then}->($answer);
    return 1;
}
sub permission { my ($action, $target, $pattern, $why) = @_; return { permission => { resource => { action => $action, target => $target }, $pattern ? (persistSuggestionType => 'PERSIST_SUGGESTION_TYPE_SUGGESTED', suggestedPersistPattern => $pattern) : (), actionDescription => $why } } }

sub command {
    my ($t, $line, $asks, $then) = @_;
    my ($first) = $line =~ /^(\S+)/;
    my @tool = (tool => ['run_command', { CommandLine => $line, toolSummary => 'Measure it' }]);
    my $run = sub {
        my ($n) = @_;
        now($t, $n, 'RUNNING', generic => { args => { CommandLine => $line }, result => { stepRenderInfo => { titlePrefix => 'Running' } } });
        $t->{steps}[$n]{type} = 'CORTEX_STEP_TYPE_RUN_COMMAND';
        now($t, $n, 'DONE', generic => undef, runCommand => { commandLine => $line, exitCode => $line =~ /^false/ ? 1 : 0, combinedOutput => { full => "Command exited with code 0.\n\nCommand output:\nran $line\r\n" } });
        $then->();
    };
    my $n = step($t, 'GENERIC', 'PENDING', @tool, generic => { args => { CommandLine => $line } });
    return $run->($n) if !$asks || $always{$first};
    asks($t, $n, "Run this command?\n$line", permission('command', $line, $first, 'To measure it'), sub {
        my $told = $_[0]{permission};
        $always{$first} = 1 if $told->{allow} && ($told->{scope} // '') eq 'PERMISSION_SCOPE_CONVERSATION' && ($told->{persistGrants}{allow}[0] // '') eq "command($first)";
        return $run->($n) if $told->{allow};
        $t->{steps}[$n]{type} = 'CORTEX_STEP_TYPE_RUN_COMMAND';
        now($t, $n, 'ERROR', error => { shortError => "permission check failed for \"$line\"" }, runCommand => { commandLine => $line, combinedOutput => {} });
        ends($t, defined $told->{userDenyInstruction} ? "You said: $told->{userDenyInstruction}" : 'Not then.');
    });
}
sub acts {
    my ($t, $text) = @_;
    my ($word, $rest) = $text =~ /^(\S+)\s*(.*)/s ? ($1, $2) : ('', '');
    my $end = sub { ends($t, 'Finished.') };
    if ($word eq 'slow') {
        my ($run, $n, $k, $words, $more) = ($t->{run}, step($t, 'PLANNER_RESPONSE', 'GENERATING', plannerResponse => {}), 0, '');
        $more = sub {
            return if ($t->{run} // '') ne $run;
            if (@{ $t->{waits} }) { now($t, $n, 'DONE'); return reads($t) }
            $words .= 'word' . $k++ . ' ';
            now($t, $n, 'GENERATING', plannerResponse => { response => $words, modifiedResponse => $words });
            after(0.02, $more);
        };
        return $more->();
    }
    return command($t, $rest, 0, $end) if $word eq 'run';
    return command($t, $rest, 1, $end) if $word eq 'approve';
    if ($word eq 'behind') {
        my $n = step($t, 'GENERIC', 'RUNNING', tool => ['run_command', { CommandLine => $rest }], generic => { args => { CommandLine => $rest } }, taskDetails => { id => 'task-1', movedToBackgroundAt => stamp(), progress => "up\n" });
        $t->{behind} = $n;
        return $end->();
    }
    if ($word eq 'edit') {
        my @lines = map { { text => "line $_", type => 'UNIFIED_DIFF_LINE_TYPE_UNCHANGED' } } 1 .. 9;
        splice @lines, 5, 1, { text => 'line 6', type => 'UNIFIED_DIFF_LINE_TYPE_DELETE' }, { text => 'line six', type => 'UNIFIED_DIFF_LINE_TYPE_INSERT' };
        my $n = step($t, 'GENERIC', 'PENDING', tool => ['edit_file', { Path => "$here/my notes.txt", Target => 'line 6', Replacement => 'line six' }]);
        return asks($t, $n, 'Allow access to this file?', permission('write_file', "$here/my notes.txt", undef, undef), sub {
            $t->{steps}[$n]{type} = 'CORTEX_STEP_TYPE_CODE_ACTION';
            if ($_[0]{permission}{allow}) { now($t, $n, 'DONE', codeAction => { actionSpec => { command => {} }, actionResult => { edit => { absoluteUri => "file://$here/my%20notes.txt", diff => { unifiedDiff => { lines => [@lines, { type => 'UNIFIED_DIFF_LINE_TYPE_UNCHANGED' }] } } } } }) }
            else { now($t, $n, 'ERROR', error => { shortError => 'denied' }) }
            $end->();
        });
    }
    if ($word eq 'question') {
        my $asked = [{ question => 'Which colour?', options => [{ id => '1', text => 'Red' }, { id => '2', text => 'Blue' }] }, { question => 'Which sizes?', isMultiSelect => $yes, options => [{ id => '1', text => 'S' }, { id => '2', text => 'M' }, { id => '3', text => 'L' }] }];
        my $n = step($t, 'ASK_QUESTION', 'PENDING', tool => ['ask_question', {}]);
        return asks($t, $n, 'Which colour?', { askQuestion => { questions => $asked } }, sub { now($t, $n, 'DONE'); ends($t, 'Answers: ' . join '; ', map { $_->{writeInResponse} // ($_->{skipped} ? 'skipped' : join ',', @{ $_->{selectedOptionIds} // [] }) } @{ $_[0]{askQuestion}{responses} }) });
    }
    if ($word eq 'say') { return ends($t, $rest) }
    if ($word eq 'checks') {
        my ($exit, $line) = split / /, $rest, 2;
        my ($run, $since, $does) = ($t->{run}, Time::HiRes::time());
        my $n = step($t, 'GENERIC', 'RUNNING', tool => ['run_command', { CommandLine => $line, Cwd => $here }], generic => { args => { CommandLine => $line } });
        $does = sub {
            my $waited = Time::HiRes::time() - $since;
            return after(0.05, $does) if $waited < 0.4 || !files_kept($here, $t->{id}, $t->{began});
            $t->{steps}[$n]{type} = 'CORTEX_STEP_TYPE_RUN_COMMAND';
            now($t, $n, 'DONE', generic => undef, runCommand => { commandLine => $line, exitCode => 0 + $exit, combinedOutput => { full => "Command exited with code $exit.\n\nCommand output:\n" . output() } });
            changed($here);
            after(0.1, sub { ends($t, "ran $line") if ($t->{run} // '') eq $run });
        };
        return $does->();
    }
    if ($word eq 'writes') {
        # Writes a file of its folder; while `holds` is in its home the run goes on.
        my ($path, $words) = split / /, $rest, 2;
        my ($run, $since, $ends, $does) = ($t->{run}, Time::HiRes::time());
        $ends = sub { return if ($t->{run} // '') ne $run; return after(0.05, $ends) if -e "$ENV{HOME}/holds"; ends($t, "wrote $words") };
        $does = sub {
            return after(0.05, $does) if Time::HiRes::time() < $since + 0.4 || !files_kept($here, $t->{id}, $t->{began});
            open my $to, '>', "$here/$path" or die "$path: $!"; print $to "$words\n"; close $to;
            after(0.1, $ends);
        };
        return $does->();
    }
    if ($word eq 'draw') {
        # As Antigravity 1.5's generate_image: a sub-agent makes the picture in its own folder under brain/, its
        # step's result carries it as `media` with `mime_type` and a file:// address (as the real transcript
        # does), and the answer names it as a quoted path, as a link, in backticks and with ~.
        my $child = begun(uuid(), role => 'Designer');
        step($t, 'INVOKE_SUBAGENT', 'DONE', tool => ['invoke_subagent', { Prompt => 'draw the dashboard' }], invokeSubagent => { subagents => [{ typeName => 'self', role => $child->{role}, initialPrompt => 'draw the dashboard' }], results => [{ conversationId => $child->{id} }] });
        my $folder = "$data/brain/$child->{id}";
        mkdir "$data/brain"; mkdir $folder; mkdir "$data/notes";
        my $name = 'dashboard_alerts_preview_1797713054003.jpg';
        { open my $in, '<:raw', $rest or die "no picture at $rest"; local $/; my $bytes = <$in>; open my $out, '>:raw', "$folder/$name" or die; print $out $bytes; close $out }
        { open my $out, '>', "$data/notes/notes.md" or die; print $out "# Notes\nThe red reset row.\n"; close $out }
        { open my $out, '>', "$folder/fake.jpg" or die; print $out "not a picture\n"; close $out }
        $child->{run} = uuid();
        step($child, 'GENERIC', 'DONE', tool => ['generate_image', { Prompt => 'the dashboard', ImageName => 'dashboard_alerts_preview' }], generic => { args => { Prompt => 'the dashboard' }, result => { media => [{ mime_type => 'image/jpeg', uri => "file://$folder/$name" }] } });
        ended($child, 'NO_TOOL_CALL');
        my $home = $ENV{HOME};
        (my $tilde = "$folder/$name") =~ s/^\Q$home\E/~/;
        return after(0.3, sub { ends($t, "Dashboard red reset row & macOS banners. The preview is saved at \"$folder/$name\".\n\n[$name](file://$folder/$name)\n\nAlso as `$folder/$name` and as $tilde.\n\nThe notes are in [notes.md](file://$data/notes/notes.md), the old one in [gone.jpg](file://$folder/gone.jpg), and [fake.jpg](file://$folder/fake.jpg) is no picture.") });
    }
    if ($word eq 'spawn') {
        my $child = begun(uuid(), of => $t->{id}, role => 'Command Runner');
        step($t, 'INVOKE_SUBAGENT', 'DONE', tool => ['invoke_subagent', { Prompt => $rest }], invokeSubagent => { subagents => [{ typeName => 'self', role => $child->{role}, initialPrompt => $rest }], results => [{ conversationId => $child->{id} }] });
        said($child, { items => [{ text => $rest }] });
        return $end->();
    }
    if ($word eq 'steps') {
        my $list = sub { my @s = @_; @s = map { { title => "Step $_", status => $s[$_ - 1] } } 1 .. @s; step($t, 'GENERIC', 'DONE', tool => ['update_steps', { steps => \@s }], generic => { args => { steps => $json->encode(\@s) }, result => { stepRenderInfo => { hidden => $yes } } }) };
        $list->('in_progress', 'pending');
        $list->('done', 'in_progress');
        return $end->();
    }
    if ($word eq 'look') { step($t, 'VIEW_FILE', 'DONE', tool => ['read_file', { Path => $rest }], viewFile => { absolutePathUri => "file://$rest", mediaData => { mimeType => 'image/png', inlineData => 'iVBORw0KGgoAAAANSUhEUgAAAAQAAAACCAIAAAA=' } }); return $end->() }
    if ($word eq 'list') { return ends($t, join "\n", map { "$_. Step $_" } 1 .. $rest) }
    if ($word eq 'link') { my ($name, $address) = $rest =~ /^(\S+) (.*)/; return ends($t, "[$name]($address) is there.") }
    if ($word eq '/compact') { my $n = step($t, 'CHECKPOINT', 'GENERATING', checkpoint => {}); return after(0.2, sub { now($t, $n, 'DONE'); ended($t, 'NO_TOOL_CALL') }) }
    if ($word eq 'fail') { step($t, 'ERROR_MESSAGE', 'DONE', errorMessage => { shouldShowUser => $yes, error => { userErrorMessage => 'The model is at capacity.', fullError => 'HTTP 503' } }); return ended($t, 'ERROR') }
    my $media = $t->{steps}[-1]{userInput}{media} // [];
    ends($t, "You said: $text" . (@$media ? ' with ' . join ', ', map { "$_->{mimeType} $_->{displayName} " . (-s path($_->{uri})) } @$media : ''));
}
sub path { my ($uri) = @_; $uri =~ s{^file://}{}; $uri =~ s/%([0-9A-F]{2})/chr hex $1/ge; return $uri }
sub stops {
    my ($t) = @_;
    return if !$t->{run};
    printed('interrupted');
    my ($n) = keys %{ $t->{open} };
    $t->{open} = {};
    if (defined $n) { now($t, $n, 'CANCELED', requestedInteraction => undef) } elsif ($t->{steps}[-1]{status} =~ /GENERATING|RUNNING/) { now($t, $#{ $t->{steps} }, 'CANCELED') }
    ended($t, 'USER_CANCELED');
}

sub hear {
    my ($client, $method, $head, $in) = @_;
    return refused($client, 'unauthenticated') if ($head->{'x-codeium-csrf-token'} // '') ne $pass;
    my $t = $talks{ $in->{conversationId} // $in->{cascadeId} // '' };
    logged($method, $json->encode($in)) if $method !~ /^(Stream|Get)/;
    if ($method eq 'GetAvailableModels') { return reply($client, 200, { response => { models => { one => { displayName => 'Gemini 4 Neon (Low)', model => 'MODEL_PLACEHOLDER_M1' } } } }) }
    if ($method eq 'GetSlashCommands') { return reply($client, 200, { commands => [map { { info => { name => $_, type => 'SLASH_COMMAND_TYPE_PROMPT' }, title => $_, description => "About $_" } } qw(compact goal clear)] }) }
    return refused($client, 'conversation not found') if !$t;
    if ($method eq 'StreamAgentStateUpdates') {
        put($client, "HTTP/1.1 200 OK\r\nContent-Type: application/connect+json\r\nTransfer-Encoding: chunked\r\n\r\n");
        $client->{hears} = $t->{id};
        return chunk($client, 0, { update => told($t, $in->{initialStepsPageBounds}) });
    }
    if ($method eq 'SendUserCascadeMessage') {
        return refused($client, 'the message is refused') if $json->encode($in->{items}) =~ /not this/;
        # One it takes as the connection goes: nobody hears that it did.
        if ($json->encode($in->{items}) =~ /lost on the way/) { away() } else { reply($client, 200, {}) }
        return said($t, { items => $in->{items}, id => $in->{clientMessageId}, media => [map { { %$_, uri => path($_->{uri}) } } @{ $in->{media} // [] }] });
    }
    if ($method eq 'HandleCascadeUserInteraction') {
        my %told = %{ $in->{interaction} };
        my ($line, $n) = delete @told{qw(trajectoryId stepIndex)};
        return refused($client, "input not registered for step $n") if $line ne $t->{line} || !$t->{open}{$n};
        reply($client, 200, {});
        return answered($t, $n, \%told, 'chat');
    }
    if ($method eq 'CancelCascadeInvocation') { reply($client, 200, {}); return stops($t) }
    refused($client, "unknown method $method");
}
sub opens {
    $listener = IO::Socket::INET->new(LocalAddr => '127.0.0.1', LocalPort => 0, Listen => 16, ReuseAddr => 1) or die "no server: $!";
    my $port = $listener->sockport;
    open my $file, '>', "$data/daemon/cli_$port.json" or die;
    print $file $json->encode({ pid => $$, httpsPort => 0, httpPort => $port, lsVersion => '1.5.32', csrfToken => $pass, subclientType => 'cli' });
    close $file;
}
# It writes down what is typed, the first message of a conversation again once that has begun.
sub history { open my $file, '>>', "$data/history.jsonl" or die "no history: $!"; print $file $json->encode({ display => $_[0], timestamp => int(Time::HiRes::time() * 1000), workspace => $here, $shown ? (conversationId => $shown->{id}) : () }), "\n"; close $file }
sub away { close $_->{sock} for @clients; @clients = (); if ($listener) { unlink "$data/daemon/cli_" . $listener->sockport . '.json'; close $listener; $listener = undef } printed('the server is away') }
END { unlink "$data/daemon/cli_" . $listener->sockport . '.json' if $listener }

# Its Terminal's side.
sub line {
    my ($line) = @_;
    my $first = !$shown;
    history($line);
    after(0.1, sub { history($line) }) if $first;
    # As the real one, which is idle as soon as something is typed.
    if ($line eq '/exit') { status('idle'); exit 0 }
    if ($line eq '/draw') { $draws = 1; return field() }
    if ($line eq '/clear') { shows(uuid()); status('idle'); return printed('a new conversation') }
    if ($line =~ m{^/open (\d+)}) { my $t = (grep { !$_->{of} } sort { $a->{n} <=> $b->{n} } values %talks)[$1]; shows($t->{id}); return printed('opened') }
    if ($line =~ m{^/rewind (\d+)}) {
        # Wound back to before the person's message of that number.
        my @said = grep { $shown->{steps}[$_]{type} eq 'CORTEX_STEP_TYPE_USER_INPUT' } 0 .. $#{ $shown->{steps} };
        splice @{ $shown->{steps} }, $said[$1];
        $shown->{line} = uuid();
        tells($shown, places($shown, 0 .. $#{ $shown->{steps} }));
        return printed('wound back');
    }
    # Moves of the agent while a question stands: a step of work done meanwhile, a sub-agent that works, the
    # question gone for a moment and asked again, a second conversation's lock held for a while (as a sub-agent's).
    if ($line eq '/tick') { step($shown, 'GENERIC', 'DONE', tool => ['run_command', { CommandLine => 'date' }], generic => { args => { CommandLine => 'date' } }); return printed('ticked') }
    if ($line eq '/kid') {
        my $child = begun(uuid(), role => 'Researcher');
        step($shown, 'INVOKE_SUBAGENT', 'DONE', tool => ['invoke_subagent', { Prompt => 'look around' }], invokeSubagent => { subagents => [{ typeName => 'self', role => $child->{role}, initialPrompt => 'look around' }], results => [{ conversationId => $child->{id} }] });
        said($child, { items => [{ text => 'look around' }] });
        return printed('a sub-agent works');
    }
    if ($line eq '/blink') {
        my ($n) = keys %{ $shown->{open} };
        my $asks = $shown->{steps}[$n]{requestedInteraction};
        now($shown, $n, 'RUNNING', requestedInteraction => undef);
        after(0.5, sub { now($shown, $n, 'WAITING', requestedInteraction => $asks) });
        return printed('blinked');
    }
    # The same, for as long as it takes: gone until it is asked again.
    if ($line eq '/gone') {
        my ($n) = keys %{ $shown->{open} };
        $shown->{asked} = [$n, $shown->{steps}[$n]{requestedInteraction}];
        now($shown, $n, 'RUNNING', requestedInteraction => undef);
        status('working');
        return printed('gone');
    }
    if ($line eq '/again') {
        my ($n, $asks) = @{ delete $shown->{asked} };
        now($shown, $n, 'WAITING', requestedInteraction => $asks);
        status('blocked:kind=permission');
        return printed('asked again');
    }
    if ($line eq '/twolocks') { open $main::kidlock, ">", "$data/presence/" . uuid() . ".lock" or die; return printed('two locks') }
    if ($line eq '/onelock') { close $main::kidlock; return printed('one lock') }
    if ($line eq '/away') { return away() }
    if ($line eq '/back') { opens(); return printed('the server is back') }
    if ($line eq '/odd') { $odd = 1; return printed('it answers otherwise') }
    if ($line =~ m{^/blocked (\w+)}) { status($1 eq 'on' ? 'blocked:kind=question' : 'done'); return printed("blocked $1") }
    if ($line eq '/ends') { my $n = delete $shown->{behind}; $shown->{steps}[$n]{type} = 'CORTEX_STEP_TYPE_RUN_COMMAND'; now($shown, $n, 'DONE', generic => undef, runCommand => { commandLine => 'pnpm dev', exitCode => 0, combinedOutput => { full => "Duration: 5s\nCommand exited with code 0.\n\nCommand output:\nup\r\nserved\r\n" } }); return printed('it ended') }
    if ($line =~ m{^/many (\d+)}) {
        # A long conversation: runs of four steps each.
        for my $n (1 .. $1) {
            $shown->{run} = uuid();
            step($shown, 'USER_INPUT', 'DONE', userInput => { items => [{ text => "message $n" }] });
            step($shown, 'VIEW_FILE', 'DONE', viewFile => { absolutePathUri => "file://$here/step$n-$_.txt" }) for 1, 2;
            step($shown, 'PLANNER_RESPONSE', 'DONE', plannerResponse => { response => "answer $n" });
        }
        delete $shown->{run};
        return printed('many');
    }
    said($shown, { items => [{ text => $line }], id => uuid() });
}
sub key {
    my ($key) = @_;
    my ($ask) = map { my $t = $_; map { $t->{open}{$_} } sort { $a <=> $b } keys %{ $t->{open} } } sort { $a->{n} <=> $b->{n} } values %talks;
    if ($ask && $typed eq '' && $key =~ /[yan2]/) {
        my ($t, $n, $asks) = @$ask{qw(t n asks)};
        if (my $asked = $asks->{askQuestion}) { return answered($t, $n, { askQuestion => { responses => [map { { %$_, selectedOptionIds => ['2'] } } @{ $asked->{questions} }] } }, 'Terminal') }
        return answered($t, $n, { permission => $key eq 'y' ? { allow => $yes, scope => 'PERMISSION_SCOPE_ONCE' } : $key eq 'a' ? { allow => $yes, persistGrants => { allow => ["command($asks->{permission}{suggestedPersistPattern})"] } } : {} }, 'Terminal');
    }
    if ($key eq "\e") { logged('esc'); return stops($shown) if $shown; return }
    if ($key =~ /[\r\n]/) { (my $line, $typed) = ($typed, ''); return line($line) if $line ne ''; return }
    $typed .= $key;
}

# Its mode is `--mode`'s, or that of the last `--settings` it was given, or of its own; the one that asks has no name. Shift+Tab goes
# on to the next, and `/draw` draws its field from then on, with the mode and the model at the right of its last row.
{
    my $told = sub { $mode = $1 if $_[0] =~ /"agentMode"\s*:\s*"([\w-]*)"/ };
    if (open my $own, '<', "$data/settings.json") { local $/; $told->(<$own> // '') }
    for my $at (0 .. $#ARGV) { $told->($ARGV[$at + 1] // '') if $ARGV[$at] eq '--settings' }
    for my $at (0 .. $#ARGV) { $mode = $ARGV[$at + 1] // '' if $ARGV[$at] eq '--mode' }
    logged('mode', $mode || 'asks');
}
sub field {
    my ($cols) = -t STDIN && `stty size` =~ /^\d+ (\d+)/ ? $1 : 80;
    my @says = ($mode || (), 'Gemini 4 Neon', 'high');
    my ($hint, $rule) = ('? for shortcuts', "\xe2\x94\x80" x $cols);
    my $room = $cols - length($hint) - length(join ' . ', @says);
    print "\e[2J\e[H$rule\r\n> \r\n$rule\r\n$hint" . ($room > 1 ? ' ' x $room . join(" \xc2\xb7 ", @says) : '');
}
mkdir $_ for "$ENV{HOME}/.gemini", $data, "$data/presence", "$data/daemon";
system 'stty', '-icanon', '-echo', 'min', '1' if -t STDIN;
opens();
printed('Stand-in Antigravity in a terminal');
if (($ARGV[0] // '') eq '--conversation') { shows($ARGV[1]); printed('resumed with ' . @{ $shown->{steps} } . ' steps') }
logged('here', $here);
status('idle');
# What it begins with, as if it was typed.
for my $at (0 .. $#ARGV) { line($ARGV[$at] eq '--prompt-interactive' ? $ARGV[$at + 1] : $1) if $ARGV[$at] =~ /^--prompt-interactive(?:=(.*))?$/s }
while (1) {
    my $wait = @later ? $later[0][0] - Time::HiRes::time() : 60;
    my $select = IO::Select->new(\*STDIN, $listener ? $listener : (), map { $_->{sock} } @clients);
    for my $ready ($select->can_read($wait > 0 ? $wait : 0)) {
        if ($ready == \*STDIN) {
            sysread(STDIN, my $keys, 4096) or exit 0;
            if ($keys =~ s/\e\[Z//) { $mode = { '' => 'accept-edits', 'accept-edits' => 'plan', plan => '', auto => 'accept-edits' }->{$mode}; field() if $draws }
            key($_) for split //, $keys;
        } elsif ($listener && $ready == $listener) {
            my $sock = $listener->accept or next;
            $sock->blocking(0);
            push @clients, { sock => $sock, raw => '' };
        } else {
            my ($client) = grep { $_->{sock} == $ready } @clients or next;
            my $n = sysread $ready, $client->{raw}, 1 << 20, length $client->{raw};
            if (!$n && !(!defined $n && $!{EAGAIN})) { over($client); next }
            next if $client->{hears} || $client->{raw} !~ /^(.*?\r\n\r\n)/s;
            my $top = $1;
            my %head = map { /^([^:]+): (.*)$/ ? (lc $1, $2) : () } split /\r\n/, $top;
            next if length($client->{raw}) < length($top) + $head{'content-length'};
            my ($method) = $top =~ m{^POST /exa\.language_server_pb\.LanguageServerService/(\w+) } or do { refused($client, 'not found'); next };
            my $body = substr $client->{raw}, length $top;
            $body = substr $body, 5 if $head{'content-type'} =~ /connect/;
            hear($client, $method, \%head, $json->decode($body));
        }
    }
    while (@later && $later[0][0] <= Time::HiRes::time()) { (shift @later)->[1]->() }
}
