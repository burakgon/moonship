#!/usr/bin/perl
# A stand-in for Pi in RPC mode (`pi --mode rpc`): JSON lines as Pi 1.10's docs/rpc.md, rpc-commands.md
# and json.md tell them, doing what the first word of each prompt asks, and writing its file of the
# conversation as Pi does (docs/session-format.md).
use strict;
use warnings;
use JSON::PP;
$| = 1;
my $json = JSON::PP->new->canonical->utf8;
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
my ($model, $level, $entries) = ('stand/neon', 'medium', 0);
sub entry {
    my ($entry) = @_;
    system('mkdir', '-p', $dir);
    my $new = !-e $file;
    open my $out, '>>', $file or return;
    print $out $json->encode({ type => 'session', version => 3, id => $session, timestamp => '2026-12-19T10:00:00.000Z', cwd => $folder }), "\n" if $new;
    $entries++;
    print $out $json->encode({ id => sprintf('e%07x', $entries + $$ * 16), timestamp => '2026-12-19T10:00:01.000Z', %$entry }), "\n";
    close $out;
}
sub out { print $json->encode($_[0]), "\n" }
sub respond { my ($in, $data, $ok) = @_; out({ type => 'response', command => $in->{type}, success => $ok // JSON::PP::true, (defined $in->{id} ? (id => $in->{id}) : ()), (defined $data ? (data => $data) : ()) }) }
my @models = (
    { provider => 'stand', id => 'neon', name => 'Neon', input => ['text', 'image'], contextWindow => 200000 },
    { provider => 'stand', id => 'argon', name => 'Argon', input => ['text'], contextWindow => 100000 },
);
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
        respond($in, { model => $described, thinkingLevel => $level, isStreaming => JSON::PP::false, isCompacting => JSON::PP::false, sessionFile => $file, sessionId => $session, messageCount => 0 });
    } elsif ($type eq 'get_available_models') {
        respond($in, { models => \@models });
    } elsif ($type eq 'get_available_thinking_levels') {
        respond($in, { levels => $model eq 'stand/argon' ? ['off'] : ['off', 'low', 'medium', 'high'] });
    } elsif ($type eq 'get_commands') {
        respond($in, { commands => [{ name => 'fix-tests', description => 'Fix failing tests', source => 'prompt' }] });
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
    } elsif ($type eq 'clear_queue') {
        respond($in, { steering => [@steering], followUp => [] });
        logged('cleared', @steering);
        @steering = ();
    } elsif ($type eq 'bash') {
        logged('bash', $in->{command}, $in->{excludeFromContext} ? 'hidden' : 'shown');
        out({ type => 'bash_execution_update', id => $in->{id}, delta => "ran $in->{command}\n" });
        respond($in, { output => "ran $in->{command}\n", exitCode => 0, cancelled => JSON::PP::false, truncated => JSON::PP::false });
    } elsif ($type eq 'abort') {
        respond($in);
    } elsif ($type eq 'prompt') {
        my $text = $in->{message} // '';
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
            said($text);
            settled(0);
        }
    } elsif ($type ne '') {
        respond($in);
    }
}
logged('stdin ended');
