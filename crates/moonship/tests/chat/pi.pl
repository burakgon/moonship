#!/usr/bin/perl
# A stand-in for Pi in RPC mode (`pi --mode rpc`): JSON lines as Pi 1.10's docs/rpc.md, rpc-commands.md
# and json.md tell them, doing what the first word of each prompt asks, and writing its file of the
# conversation as Pi does (docs/session-format.md). A copy of another (`--fork FILE`) it makes as Pi
# 1.11.0 does (`SessionManager.forkFrom`), and with Moonship's extension for it (`--extension`,
# src/chat/drive/pi/back.mjs) it goes back in the conversation as that has Pi do. `pi.log` in the home
# says how it was begun and what was said in the conversation it began in (`holds`) or as a copy of
# (`copied`), then what it is told, and what is on the way to where it went `back` to.
use strict;
use warnings;
use JSON::PP;
use Time::HiRes qw(time);
$| = 1;
my $json = JSON::PP->new->canonical->utf8;
# A message `checks EXIT LINE` has a stand-in tell of a command it does not run: it printed what `printed` in its
# home holds, and while `changes` is there a file of its folder changes after it.
sub printed { open my $from, '<', "$ENV{HOME}/printed" or return "done\n"; local $/; return scalar <$from> }
sub changed { my ($folder) = @_; return unless -e "$ENV{HOME}/changes"; select undef, undef, undef, 0.05; open my $to, '>', "$folder/later.txt" or die "later.txt: $!"; print $to Time::HiRes::time(), "\n"; close $to }
sub logged { open my $log, '>>', "$ENV{HOME}/pi.log" or return; print $log "@_\n"; close $log }
logged('argv', @ARGV);
my ($session) = join(' ', @ARGV) =~ /--session-id (\S+)/;
$session //= '0197a4c2-0000-7000-8000-000000000000';
my $folder = $ENV{PWD};
(my $safe = $folder) =~ s{^/}{};
$safe =~ s{[/\\:]}{-}g;
my $dir = "$ENV{HOME}/.pi/agent/sessions/--$safe--";
my $file = do {
    my $d;
    my ($found) = opendir($d, $dir) ? grep { /_\Q$session\E\.jsonl$/ } readdir($d) : ();
    $found ? "$dir/$found" : "$dir/2026-12-19T10-00-00-000Z_$session.jsonl";
};
my @models = (
    { provider => 'stand', id => 'neon', name => 'Neon', input => ['text', 'image'], contextWindow => 200000 },
    { provider => 'stand', id => 'argon', name => 'Argon', input => ['text'], contextWindow => 100000 },
);
my ($model, $level, $name, $leaf, %row) = ('stand/neon', 'medium');
sub now { my $now = time; my @at = gmtime $now; return sprintf '%04d-%02d-%02dT%02d:%02d:%02d.%03dZ', $at[5] + 1900, $at[4] + 1, @at[3, 2, 1, 0], ($now - int $now) * 1000 }
sub written {
    my @lines = @_;
    system('mkdir', '-p', $dir);
    open my $out, '>>', $file or die "$file: $!";
    print $out map { $json->encode($_) . "\n" } @lines;
    close $out;
}
sub head { return { type => 'session', version => 3, id => $session, timestamp => now(), cwd => $folder, @_ } }
sub entry {
    my ($entry) = @_;
    my $id;
    do { $id = sprintf 'e%07x', rand 1 << 28 } while $row{$id};
    my $added = { id => $id, parentId => $leaf, timestamp => now(), %$entry };
    written(-e $file ? () : head(), $added);
    $row{ $leaf = $id } = $added;
}
# The rows of a file. One whose last line is not finished gets its end, whoever writes it.
sub rows {
    my ($path) = @_;
    open my $in, '<', $path or return;
    my @lines = <$in>;
    close $in;
    if (@lines && $lines[-1] !~ /\n\z/) { open my $out, '>>', $path or die "$path: $!"; print $out "\n" }
    return grep { ref } map { eval { $json->decode($_) } } @lines;
}
sub dies { print STDERR "$_[0]\n"; exit 1 }
sub given { my ($flag) = @_; return map { $ARGV[$_] eq $flag ? $ARGV[$_ + 1] : () } 0 .. $#ARGV - 1 }
# The rows on the way to where it stands, and what was said and run in them.
sub way { my @way; for (my $at = $leaf; defined $at; $at = $row{$at}{parentId}) { unshift @way, $row{$at} } return @way }
sub on_the_way {
    my @said;
    for my $message (map { $_->{message} // () } way()) {
        push @said, map { $_->{text} // () } @{ $message->{content} } if ref $message->{content};
        push @said, "!$message->{command}" if defined $message->{command};
    }
    return $json->encode(\@said);
}
my ($from) = given('--fork');
# The command of Moonship's extension, unless this Pi is one that takes none.
my ($goes_back) = grep { open my $in, '<', $_ or dies("Error: Cannot load extension $_"); join('', <$in>) =~ /registerCommand\("moonship-back"/ } given('--extension');
$goes_back = undef if -e "$ENV{HOME}/pi-takes-none";
if (defined $from) {
    dies("Session already exists with id '$session'") if -e $file;
    my ($first, @copied) = rows($from);
    dies("Error: Cannot fork: source session file is empty or invalid: $from") if !$first || $first->{type} ne 'session';
    written(head(parentSession => $from), grep { $_->{type} ne 'session' } @copied);
}
if (-e $file) {
    for (grep { $_->{type} ne 'session' } rows($file)) { $row{ $leaf = $_->{id} } = $_ }
    for my $row (way()) {
        my $message = $row->{message} // {};
        my $used = $row->{type} eq 'model_change' ? "$row->{provider}/$row->{modelId}" : join '/', $message->{provider} // '', $message->{model} // '';
        $model = $used if grep { "$_->{provider}/$_->{id}" eq $used } @models;
        $name = $row->{name} if $row->{type} eq 'session_info';
    }
    logged(defined $from ? 'copied' : 'holds', on_the_way());
}
# Moonship's extension: to before a message, unless something was written there since. Why not, if not.
sub back {
    my ($to) = @_;
    my $row = $row{$to} or return 'it has no record of that message any more.';
    my %way = map { $_->{id} => 1 } way();
    return undef if !$way{$to} && (!defined $row->{parentId} || $way{ $row->{parentId} });
    return 'an extension of its own stopped it.' if -e "$ENV{HOME}/pi-stays";
    $leaf = $row->{parentId};
    logged('back', on_the_way());
    return undef;
}
sub out { print $json->encode($_[0]), "\n" }
sub respond { my ($in, $data, $ok) = @_; out({ type => 'response', command => $in->{type}, success => $ok // JSON::PP::true, (defined $in->{id} ? (id => $in->{id}) : ()), (defined $data ? (data => $data) : ()) }) }
my (@later, @steering);
sub take {
    return shift @later if @later;
    my $line = <STDIN>;
    return undef unless defined $line;
    return $json->decode($line);
}
sub said {
    my ($text) = @_;
    out({ type => 'message_start', message => { role => 'assistant', content => [], stopReason => 'pending' } });
    out({ type => 'message_update', assistantMessageEvent => { type => 'thinking_start', contentIndex => 0 } });
    out({ type => 'message_update', assistantMessageEvent => { type => 'thinking_delta', contentIndex => 0, delta => 'Reading it.' } });
    out({ type => 'message_update', assistantMessageEvent => { type => 'thinking_end', contentIndex => 0, content => 'Reading it.' } });
    out({ type => 'message_update', assistantMessageEvent => { type => 'text_start', contentIndex => 1 } });
    out({ type => 'message_update', assistantMessageEvent => { type => 'text_delta', contentIndex => 1, delta => $_ } }) for ('You ', 'said: ', $text);
    out({ type => 'message_update', assistantMessageEvent => { type => 'text_end', contentIndex => 1, content => "You said: $text" } });
    my $message = { role => 'assistant', content => [{ type => 'thinking', thinking => 'Reading it.' }, { type => 'text', text => "You said: $text" }], stopReason => 'stop', provider => 'stand', model => (split m{/}, $model)[1] };
    out({ type => 'message_end', message => $message });
    entry({ type => 'message', message => $message });
}
sub user {
    my ($text) = @_;
    my $message = { role => 'user', content => [{ type => 'text', text => $text }] };
    out({ type => 'message_start', message => $message });
    out({ type => 'message_end', message => $message });
    entry({ type => 'message', message => $message });
}
# After an abort Pi may settle without saying so (Orca's fixture stop-mid-tool.jsonl).
sub settled { out({ type => 'agent_end', willRetry => JSON::PP::false }); out({ type => 'agent_settled', ($_[0] ? () : (aborted => JSON::PP::false)) }) }
while (defined(my $in = take())) {
    my $type = $in->{type} // '';
    if ($type eq 'get_state') {
        my ($provider, $id) = split m{/}, $model;
        my ($described) = grep { $_->{provider} eq $provider && $_->{id} eq $id } @models;
        respond($in, { model => $described, thinkingLevel => $level, isStreaming => JSON::PP::false, isCompacting => JSON::PP::false, sessionFile => $file, sessionId => $session, (defined $name ? (sessionName => $name) : ()), messageCount => 0 });
    } elsif ($type eq 'get_available_models') {
        respond($in, { models => \@models });
    } elsif ($type eq 'get_available_thinking_levels') {
        respond($in, { levels => $model eq 'stand/argon' ? ['off'] : ['off', 'low', 'medium', 'high'] });
    } elsif ($type eq 'get_commands') {
        respond($in, { commands => [($goes_back ? { name => 'moonship-back', description => 'Moonship', source => 'extension' } : ()), { name => 'fix-tests', description => 'Fix failing tests', source => 'prompt' }] });
    } elsif ($type eq 'get_session_stats') {
        respond($in, { sessionId => $session, contextUsage => { tokens => 1200, contextWindow => 200000, percent => 0.6 } });
    } elsif ($type eq 'set_model') {
        my ($described) = grep { $_->{provider} eq $in->{provider} && $_->{id} eq $in->{modelId} } @models;
        if (!$described) { respond($in, undef, JSON::PP::false); next }
        $model = "$in->{provider}/$in->{modelId}";
        logged('model', $model);
        entry({ type => 'model_change', provider => $in->{provider}, modelId => $in->{modelId} });
        respond($in, $described);
    } elsif ($type eq 'set_thinking_level') {
        $level = $in->{level};
        logged('level', $level);
        respond($in);
    } elsif ($type eq 'set_session_name') {
        $name = $in->{name};
        entry({ type => 'session_info', name => $name });
        out({ type => 'session_info_changed', name => $name });
        respond($in);
    } elsif ($type eq 'clear_queue') {
        respond($in, { steering => [@steering], followUp => [] });
        logged('cleared', @steering);
        @steering = ();
    } elsif ($type eq 'bash') {
        logged('bash', $in->{command}, $in->{excludeFromContext} ? 'hidden' : 'shown');
        out({ type => 'bash_execution_update', id => $in->{id}, delta => "ran $in->{command}\n" });
        entry({ type => 'message', message => { role => 'bashExecution', command => $in->{command}, output => "ran $in->{command}\n", exitCode => 0, cancelled => JSON::PP::false, truncated => JSON::PP::false, excludeFromContext => $in->{excludeFromContext} } });
        respond($in, { output => "ran $in->{command}\n", exitCode => 0, cancelled => JSON::PP::false, truncated => JSON::PP::false });
    } elsif ($type eq 'abort') {
        respond($in);
    } elsif ($type eq 'compact') {
        my $refused = 'Nothing to compact (session too small)';
        my $may = 1 < grep { ($_->{message}{role} // '') eq 'user' } way();
        my %result = (summary => 'Summed up.', firstKeptEntryId => $leaf, tokensBefore => 1200, estimatedTokensAfter => 300);
        logged('compact', $may ? 'done' : 'refused', grep { defined } $in->{customInstructions});
        out({ type => 'compaction_start', reason => 'manual' });
        entry({ type => 'compaction', %result }) if $may;
        out({ type => 'compaction_end', reason => 'manual', aborted => JSON::PP::false, willRetry => JSON::PP::false, ($may ? (result => \%result) : (errorMessage => "Compaction failed: $refused")) });
        out({ type => 'response', id => $in->{id}, command => $type, ($may ? (success => JSON::PP::true, data => \%result) : (success => JSON::PP::false, error => $refused)) });
    } elsif ($type eq 'prompt') {
        my $text = $in->{message} // '';
        # An extension's command runs at once, and is answered alike where it threw.
        if ($goes_back && $text =~ m{^/moonship-back (.*)}) {
            my $why = back($1);
            out({ type => 'extension_error', extensionPath => 'command:moonship-back', event => 'command', error => $why }) if defined $why;
            respond($in, { disposition => 'handled' });
            next;
        }
        my $pictures = scalar @{ $in->{images} // [] };
        logged('prompt', $text, $pictures ? "pictures $pictures" : ());
        my ($word) = $text =~ /^(\S+)/;
        $word //= '';
        exit 4 if $word eq 'unsure';
        respond($in, { disposition => 'started' });
        out({ type => 'agent_start' });
        out({ type => 'turn_start' });
        # Every run opens with the prompt's sections, never shown.
        out({ type => $_, message => { role => 'system', content => '', sections => { preamble => 'You are a coding agent.' } } }) for ('message_start', 'message_end');
        user($text);
        if ($word eq 'run') {
            my $call = { type => 'toolCall', id => 'call_1', name => 'bash', arguments => { command => 'cargo bench' } };
            out({ type => 'message_start', message => { role => 'assistant', content => [], stopReason => 'pending' } });
            out({ type => 'message_update', assistantMessageEvent => { type => 'toolcall_end', contentIndex => 0, toolCall => $call } });
            out({ type => 'message_end', message => { role => 'assistant', content => [$call], stopReason => 'toolUse' } });
            out({ type => 'tool_execution_start', toolCallId => 'call_1', toolName => 'bash', args => $call->{arguments} });
            out({ type => 'tool_execution_update', toolCallId => 'call_1', toolName => 'bash', partialResult => { content => [{ type => 'text', text => 'bench' }] } });
            out({ type => 'tool_execution_end', toolCallId => 'call_1', toolName => 'bash', result => { content => [{ type => 'text', text => 'bench ok' }] }, isError => JSON::PP::false, durationMs => 12 });
            said('ran it');
            settled(0);
        } elsif ($word eq 'checks') {
            my ($exit, $command) = $text =~ /^\S+ (\d+) (.+)$/;
            my $call = { type => 'toolCall', id => 'call_c' . keys(%row), name => 'bash', arguments => { command => $command } };
            out({ type => 'message_start', message => { role => 'assistant', content => [], stopReason => 'pending' } });
            out({ type => 'message_update', assistantMessageEvent => { type => 'toolcall_end', contentIndex => 0, toolCall => $call } });
            out({ type => 'message_end', message => { role => 'assistant', content => [$call], stopReason => 'toolUse' } });
            out({ type => 'tool_execution_start', toolCallId => $call->{id}, toolName => 'bash', args => $call->{arguments} });
            my $printed = printed();
            out({ type => 'tool_execution_end', toolCallId => $call->{id}, toolName => 'bash', result => { content => [{ type => 'text', text => $exit ? "$printed\n\nCommand exited with code $exit" : $printed }] }, isError => $exit ? JSON::PP::true : JSON::PP::false, durationMs => 1200 });
            changed('.');
            said("ran $command");
            settled(0);
        } elsif ($word eq 'ask') {
            out({ type => 'extension_ui_request', id => 'ui-1', method => 'confirm', title => 'Run cargo bench?', message => 'It takes a minute.' });
            while (defined(my $next = take())) {
                if (($next->{type} // '') eq 'extension_ui_response') {
                    logged('answer', $json->encode($next));
                    last;
                }
                push @later, $next;
            }
            said('asked');
            settled(0);
        } elsif ($word eq 'wait') {
            # Works until it is aborted; what is sent meanwhile waits in its queue.
            while (defined(my $next = take())) {
                my $kind = $next->{type} // '';
                if ($kind eq 'prompt' && ($next->{streamingBehavior} // '') eq 'steer') {
                    push @steering, $next->{message};
                    logged('steer', $next->{message});
                    respond($next, { disposition => 'queued' });
                } elsif ($kind eq 'clear_queue') {
                    respond($next, { steering => [@steering], followUp => [] });
                    logged('cleared', @steering);
                    @steering = ();
                } elsif ($kind eq 'abort') {
                    out({ type => 'message_end', message => { role => 'assistant', content => [], stopReason => 'aborted' } });
                    settled(1);
                    # Its answer comes after it settled.
                    respond($next);
                    last;
                } else {
                    push @later, $next;
                }
            }
        } else {
            # A turn that writes a file of its folder.
            if ($text =~ /^writes (\S+) (.+)$/) { open my $to, '>', $1 or die "$1: $!"; print $to "$2\n" }
            said($text);
            settled(0);
        }
    } elsif ($type ne '') {
        respond($in);
    }
}
logged('stdin ended');
