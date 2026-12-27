#!/usr/bin/perl
# A stand-in for an ACP agent (`agy acp`): JSON-RPC 2.0 lines as agy 1.5.32 spoke them on this Mac
# (engine/real/out/agy-*.jsonl), doing what the first word of each prompt asks.
use strict;
use warnings;
use JSON::PP;
use POSIX ();
use Time::HiRes ();
$| = 1;
my $json = JSON::PP->new->canonical->utf8;
sub logged { open my $log, '>>', "$ENV{HOME}/acp.log" or return; print $log "@_\n"; close $log }
logged('argv', @ARGV);
logged('pid', $$);
# With acp-folders in its home it takes folders beside its own.
# A message `checks EXIT LINE` has a stand-in tell of a command it does not run: it printed what `printed` in its
# home holds, and while `changes` is there a file of its folder changes after it.
sub printed { open my $from, '<', "$ENV{HOME}/printed" or return "done\n"; local $/; return scalar <$from> }
sub changed { my ($folder) = @_; return unless -e "$ENV{HOME}/changes"; select undef, undef, undef, 0.05; open my $to, '>', "$folder/later.txt" or die "later.txt: $!"; print $to Time::HiRes::time(), "\n"; close $to }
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
    my ($call, $of, @options) = @_;
    @options = (['allow', 'Allow', 'allow_once'], ['deny', 'Deny', 'reject_once']) unless @options;
    my $id = '' . ++$asked;
    out({ id => $id, method => 'session/request_permission', params => { sessionId => $of // $session, toolCall => $call,
        options => [map { { optionId => $_->[0], name => $_->[1], kind => $_->[2] } } @options] } });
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
        # Told so in its home, it takes MCP servers at an address, too, or takes up no conversation again.
        my %can = -e "$ENV{HOME}/begins-anew" ? () : (loadSession => JSON::PP::true, sessionCapabilities => { resume => {}, -e "$ENV{HOME}/acp-folders" ? (additionalDirectories => {}) : () });
        $can{mcpCapabilities} = { http => JSON::PP::true, sse => JSON::PP::false } if -e "$ENV{HOME}/takes-addresses";
        out({ id => $id, result => { protocolVersion => 1, agentCapabilities => \%can, agentInfo => { name => 'Stand-in ACP' } } });
    } elsif ($method =~ m{^session/(?:new|resume|load)$}) {
        $session = $in->{params}{sessionId} // sprintf('0db659c0-9820-4d54-a333-%012x', $$);
        logged('session', $method, $session);
        logged('works in', $in->{params}{cwd} // '');
        # A load tells all of the conversation: a message of before this chat, and those it was given since.
        if ($method eq 'session/load' && open my $log, '<', "$ENV{HOME}/acp.log") {
            for my $said ('an older question', map { /^prompt (.*)$/ ? $1 : () } <$log>) {
                update({ sessionUpdate => 'user_message_chunk', content => { type => 'text', text => $said } });
                chunk("You said: $said");
            }
        }
        logged('servers', $json->encode($in->{params}{mcpServers}));
        # How it takes servers: after `slow N` seconds, in which it reads nothing, or not at all, with the words after
        # `refuse`. After `lost` it says those of every conversation, with servers or without.
        if (open my $how, '<', "$ENV{HOME}/servers") {
            my ($word, $rest) = <$how> =~ /^(\S+) ?(.*)$/;
            my $given = @{ $in->{params}{mcpServers} };
            select undef, undef, undef, $rest if $given && $word eq 'slow';
            if ($word eq 'lost' || $given && $word eq 'refuse') { out({ id => $id, error => { code => -32602, message => $rest } }); next }
        }
        # As Antigravity, which writes down the tools of a server of its own list once that has told them: each line of
        # `tells-tools` is such a folder under its home, and after how many seconds.
        if (open my $folders, '<', "$ENV{HOME}/tells-tools") {
            local $SIG{CHLD} = 'IGNORE';
            while (<$folders>) {
                my ($folder, $seconds) = split;
                next if fork;
                close STDIN; close STDOUT;
                select undef, undef, undef, $seconds;
                my $at = $ENV{HOME};
                for (split '/', $folder) { $at .= "/$_"; mkdir $at }
                utime undef, undef, $at;
                logged('tools', $folder);
                POSIX::_exit(0);
            }
        }
        logged('folders', $method, @{ $in->{params}{additionalDirectories} }) if $in->{params}{additionalDirectories};
        out({ id => $id, result => { sessionId => $session, models => { availableModels => [{ modelId => 'neon-low', name => 'Neon (Low)' }], currentModelId => 'neon-low' },
            modes => { currentModeId => 'default', availableModes => [{ id => 'default', name => 'Default' }, { id => 'accept-edits', name => 'Accept edits' }, { id => 'plan', name => 'Plan' }] } } });
        logged('has its servers') if @{ $in->{params}{mcpServers} };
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
        } elsif ($word eq 'checks') {
            # A command, its output and exit apart as OpenCode gives them.
            my ($exit, $line) = $text =~ /^\S+ (\d+) (.+)$/;
            my $call = 'call_c' . ++$asked;
            update({ sessionUpdate => 'tool_call', toolCallId => $call, title => 'bash', kind => 'execute', status => 'pending', rawInput => {} });
            update({ sessionUpdate => 'tool_call_update', toolCallId => $call, status => 'in_progress', rawInput => { command => $line, workdir => $ENV{PWD} } });
            select undef, undef, undef, 0.05;
            my $printed = printed();
            update({ sessionUpdate => 'tool_call_update', toolCallId => $call, status => 'completed', content => [{ type => 'content', content => { type => 'text', text => $printed } }], rawOutput => { output => $printed, metadata => { exit => 0 + $exit, output => $printed } } });
            changed('.');
            chunk("ran $line");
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
        } elsif ($word eq 'plan') {
            # The plan to start on, what follows the word, as each program's public source sends it: Qwen Code
            # 0.31.0 as the call's content and input, Kimi Code 2.11.0 behind its file's path, Gemini CLI 0.74.1
            # only that path, in the title.
            my ($plan) = $text =~ /^plan (.*)/s;
            my ($name) = $0 =~ m{([^/]+)$};
            my $file = "$ENV{HOME}/plans/plan.md";
            my $said = sub { { type => 'content', content => { type => 'text', text => $_[0] } } };
            my ($call, @options);
            if ($name eq 'qwen') {
                $call = { toolCallId => 'call_p', status => 'pending', title => 'Plan:', kind => 'switch_mode', locations => [], content => [$said->($plan)],
                    rawInput => { plan => $plan }, _meta => { toolName => 'exit_plan_mode' } };
                @options = (['restore_previous', 'Yes, restore previous mode (default)', 'allow_once'], ['proceed_always', 'Yes, and auto-accept edits', 'allow_always'],
                    ['proceed_once', 'Yes, and manually approve edits', 'allow_once'], ['cancel', 'No, keep planning (esc)', 'reject_once']);
            } elsif ($name eq 'kimi') {
                my $shown = $said->("Plan saved to: $file\n\n$plan");
                update({ sessionUpdate => 'tool_call', toolCallId => '1:call_p', title => 'Presenting plan and exiting plan mode', kind => 'other', status => 'in_progress', rawInput => {}, content => [$shown, $said->('{}')] });
                $call = { toolCallId => '1:call_p', title => 'ExitPlanMode', content => [$shown, $said->('Requesting approval to Presenting plan and exiting plan mode')] };
                @options = (['plan_approve', 'Approve', 'allow_once'], ['plan_revise', 'Revise', 'reject_once'], ['plan_reject_and_exit', 'Reject and Exit', 'reject_once']);
            } else {
                $call = { toolCallId => 'call_p', status => 'pending', title => "Requesting plan approval for: $file", kind => 'other', locations => [], content => [] };
                update({ sessionUpdate => 'tool_call', %$call });
                @options = (['proceed_once', 'Allow', 'allow_once'], ['cancel', 'Reject', 'reject_once']);
            }
            my $chosen = permission($call, undef, @options)->{optionId} // '';
            my $yes = $chosen =~ /^(restore_previous|proceed_|plan_approve)/;
            update({ sessionUpdate => 'tool_call_update', toolCallId => $call->{toolCallId}, status => $yes || $name eq 'kimi' ? 'completed' : 'failed', content => [$said->($yes ? 'User approved.' : 'Plan mode remains active.')] });
            chunk($yes ? 'Building it.' : 'What should change?') unless $name eq 'qwen' && !$yes;
            out({ id => $id, result => { stopReason => 'end_turn' } });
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
