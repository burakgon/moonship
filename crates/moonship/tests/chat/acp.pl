#!/usr/bin/perl
# A stand-in for an ACP agent (`agy acp`): JSON-RPC 2.0 lines as agy 1.5.32 spoke them on this Mac
# (engine/real/out/agy-*.jsonl), doing what the first word of each prompt asks.
use strict;
use warnings;
use JSON::PP;
$| = 1;
my $json = JSON::PP->new->canonical->utf8;
sub logged { open my $log, '>>', "$ENV{HOME}/acp.log" or return; print $log "@_\n"; close $log }
logged('argv', @ARGV);
sub out { print $json->encode({ jsonrpc => '2.0', %{ $_[0] } }), "\n" }
my @later;
sub take {
    return shift @later if @later;
    my $line = <STDIN>;
    return undef unless defined $line;
    return $json->decode($line);
}
my ($session, $asked) = ('', 0);
# Whether the client told that it knows sub-agents: else none is named to it (the protocol's page on them).
my $names;
sub update { out({ method => 'session/update', params => { sessionId => $_[1] // $session, update => $_[0] } }) }
sub chunk { update({ sessionUpdate => 'agent_message_chunk', content => { type => 'text', text => $_ } }) for @_ }
sub permission {
    my ($call, $of) = @_;
    my $id = '' . ++$asked;
    out({ id => $id, method => 'session/request_permission', params => { sessionId => $of // $session, toolCall => $call,
        options => [{ optionId => 'allow', name => 'Allow', kind => 'allow_once' }, { optionId => 'deny', name => 'Deny', kind => 'reject_once' }] } });
    while (defined(my $in = take())) {
        if (defined $in->{id} && !defined $in->{method} && "$in->{id}" eq $id) {
            logged('answer', $json->encode($in->{result}));
            return $in->{result}{outcome};
        }
        if (($in->{method} // '') eq 'session/cancel') { logged('cancel'); push @later, $in; next }
        push @later, $in;
    }
    exit 0;
}
# What it tells of its sub-agent `sess-bench`, and what that one says.
sub helper { update({ sessionUpdate => 'subagent_update', sessionId => 'sess-bench', @_ }) if $names }
sub inside { update($_[0], 'sess-bench') if $names }
while (defined(my $in = take())) {
    my $method = $in->{method} // '';
    my $id = $in->{id};
    if ($method eq 'initialize') {
        $names = ref($in->{params}{clientCapabilities}{subagents}) eq 'HASH';
        out({ id => $id, result => { protocolVersion => 1, agentCapabilities => { loadSession => JSON::PP::true, sessionCapabilities => { resume => {} } }, agentInfo => { name => 'Stand-in ACP' } } });
    } elsif ($method eq 'session/new' || $method eq 'session/resume') {
        $session = $in->{params}{sessionId} // sprintf('0db659c0-9820-4d54-a333-%012x', $$);
        logged('session', $method, $session);
        out({ id => $id, result => { sessionId => $session, models => { availableModels => [{ modelId => 'neon-low', name => 'Neon (Low)' }], currentModelId => 'neon-low' },
            modes => { currentModeId => 'default', availableModes => [{ id => 'default', name => 'Default' }, { id => 'accept-edits', name => 'Accept edits' }, { id => 'plan', name => 'Plan' }] } } });
    } elsif ($method eq 'session/prompt') {
        my $text = join '', map { $_->{text} // '' } @{ $in->{params}{prompt} };
        logged('prompt', $text);
        my ($word) = $text =~ /^(\S+)/;
        $word //= '';
        exit 4 if $word eq 'unsure';
        # What it can do, told before it read the prompt; then it is lost.
        if ($word eq 'commands') {
            update({ sessionUpdate => 'available_commands_update', availableCommands => [{ name => 'goal', description => 'Run until done.' }] });
            update({ sessionUpdate => 'current_mode_update', currentModeId => 'default' });
            exit 4;
        }
        update({ sessionUpdate => 'user_message_chunk', content => { type => 'text', text => $text } });
        if ($word eq 'approve') {
            my $call = { toolCallId => 'call_1', title => 'cargo bench', kind => 'execute', status => 'pending', rawInput => { CommandLine => 'cargo bench', toolSummary => 'Measure it' } };
            update({ sessionUpdate => 'tool_call', %$call, status => 'in_progress' });
            my $outcome = permission($call);
            my $ok = ($outcome->{optionId} // '') eq 'allow';
            update({ sessionUpdate => 'tool_call_update', toolCallId => 'call_1', status => $ok ? 'completed' : 'failed', content => [{ type => 'content', content => { type => 'text', text => $ok ? 'bench ok' : 'denied' } }] });
            update({ sessionUpdate => 'tool_call', toolCallId => 'call_2', title => 'src/a.rs', kind => 'edit', status => 'completed', content => [{ type => 'diff', path => "$ENV{PWD}/src/a.rs", oldText => "a\n", newText => "b\nc\n" }] }) if $ok;
            chunk('Finished.');
            out({ id => $id, result => { stopReason => 'end_turn' } });
        } elsif ($word eq 'titled') {
            # A command named only in the call's title, as an agent may.
            my $outcome = permission({ toolCallId => 'call_t', title => 'cargo bench --quick', kind => 'execute', status => 'pending' });
            chunk('Finished.');
            out({ id => $id, result => { stopReason => 'end_turn' } });
        } elsif ($word eq 'edits') {
            my $outcome = permission({ toolCallId => 'call_e', title => 'src/a.rs', kind => 'edit', status => 'pending', content => [{ type => 'diff', path => "$ENV{PWD}/src/a.rs", oldText => "a\n", newText => "b\n" }] });
            chunk('Finished.');
            out({ id => $id, result => { stopReason => 'end_turn' } });
        } elsif ($word eq 'look') {
            # A picture a tool gave, the pixel that is in `data`.
            my ($data) = $text =~ /^look (\S+)/;
            update({ sessionUpdate => 'tool_call', toolCallId => 'call_l', title => 'Screenshot', kind => 'other', status => 'in_progress' });
            update({ sessionUpdate => 'tool_call_update', toolCallId => 'call_l', status => 'completed', content => [
                { type => 'content', content => { type => 'text', text => 'The page' } }, { type => 'content', content => { type => 'image', mimeType => 'image/png', data => $data } }] });
            chunk('Seen.');
            out({ id => $id, result => { stopReason => 'end_turn' } });
        } elsif ($word eq 'full') {
            # How full the conversation is, and what it cost.
            chunk('Told.');
            update({ sessionUpdate => 'usage_update', used => 53000, size => 200000, cost => { amount => 0.42, currency => 'USD' } });
            out({ id => $id, result => { stopReason => 'end_turn' } });
        } elsif ($word eq 'helper' || $word eq 'helper-stops') {
            # A sub-agent that works past the turn: it asks, or is stopped; then the agent goes on by itself.
            chunk('One runs the bench.');
            helper(title => 'Bench runner', description => 'Measures', capabilities => { cancel => {} });
            inside({ sessionUpdate => 'session_message', messageId => 'm1', senderSessionId => $session, recipientSessionId => 'sess-bench', content => [{ type => 'text', text => 'Run cargo bench.' }] });
            helper(state => { state => 'running' });
            inside({ sessionUpdate => 'agent_message_chunk', content => { type => 'text', text => 'I run it now.' } });
            inside({ sessionUpdate => 'usage_update', used => 9, size => 10 });
            out({ id => $id, result => { stopReason => 'end_turn' } });
            next unless $names;
            if ($word eq 'helper') {
                my $call = { toolCallId => 'call_1', title => 'cargo bench', kind => 'execute', status => 'pending', rawInput => { command => 'cargo bench' } };
                inside({ sessionUpdate => 'tool_call', %$call });
                my $ok = (permission($call, 'sess-bench')->{optionId} // '') eq 'allow';
                inside({ sessionUpdate => 'tool_call_update', toolCallId => 'call_1', status => $ok ? 'completed' : 'failed', content => [{ type => 'content', content => { type => 'text', text => 'bench ok' } }] });
                helper(state => { state => 'idle', stopReason => 'end_turn' });
            } else {
                while (defined(my $next = take())) {
                    next unless ($next->{method} // '') eq 'session/cancel';
                    logged('cancel', $next->{params}{sessionId});
                    helper(state => { state => 'idle', stopReason => 'cancelled' });
                    last;
                }
            }
            chunk('It is back.');
        } elsif ($word eq 'wait') {
            chunk('Working');
            my $call = { toolCallId => 'call_w', title => 'sleep 60', kind => 'execute', status => 'pending', rawInput => { command => 'sleep 60' } };
            my $outcome = permission($call);
            logged('outcome', $outcome->{outcome});
            while (defined(my $next = take())) {
                if (($next->{method} // '') eq 'session/cancel') {
                    out({ id => $id, result => { stopReason => 'cancelled' } });
                    last;
                }
            }
        } else {
            update({ sessionUpdate => 'agent_thought_chunk', content => { type => 'text', text => 'Reading it.' } });
            chunk('You ', 'said: ', $text);
            out({ id => $id, result => { stopReason => 'end_turn' } });
        }
    } elsif ($method eq 'session/set_mode') {
        # Told `refuse-modes` in its home, it takes no mode.
        my $mode = $in->{params}{modeId} // '';
        if (-e "$ENV{HOME}/refuse-modes") {
            logged('mode refused', $mode);
            out({ id => $id, error => { code => -32603, message => 'No such mode here.' } });
        } else {
            logged('mode', $mode);
            out({ id => $id, result => {} });
        }
    } elsif (defined $id && $method ne '') {
        out({ id => $id, result => {} });
    }
}
logged('stdin ended');
