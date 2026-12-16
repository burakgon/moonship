#!/usr/bin/perl
# A stand-in for `codex app-server`: JSON-RPC 2.0 lines as Codex 0.178 speaks them (codex-json/, the
# real handshake in engine/real/out/codex-handshake.jsonl), doing what the first word of each message asks.
use strict;
use warnings;
use JSON::PP;
$| = 1;
my $json = JSON::PP->new->canonical->utf8;
sub logged { open my $log, '>>', "$ENV{HOME}/codex.log" or return; print $log "@_\n"; close $log }
logged('argv', @ARGV);
logged('pid', $$);
sub out { print $json->encode($_[0]), "\n" }
sub note { my ($method, %params) = @_; out({ method => $method, params => \%params }) }
my @later;
sub take {
    return shift @later if @later;
    my $line = <STDIN>;
    return undef unless defined $line;
    return $json->decode($line);
}
my ($thread, $turn, $asked, $n) = ('', '', 100, 0);
sub ask {
    my ($method, %params) = @_;
    my $id = ++$asked;
    out({ id => $id, method => $method, params => { threadId => $thread, turnId => $turn, %params } });
    while (defined(my $in = take())) {
        if (defined $in->{id} && !defined $in->{method} && $in->{id} == $id) {
            logged('answer', $json->encode($in->{result} // $in->{error}));
            return $in->{result};
        }
        push @later, $in;
    }
    exit 0;
}
sub agent_message {
    my ($text) = @_;
    my $id = 'msg-' . ++$n;
    note('item/started', threadId => $thread, turnId => $turn, item => { type => 'agentMessage', id => $id, text => '' });
    note('item/agentMessage/delta', threadId => $thread, turnId => $turn, itemId => $id, delta => $_) for split /(?<= )/, $text;
    note('item/completed', threadId => $thread, turnId => $turn, item => { type => 'agentMessage', id => $id, text => $text, phase => 'final_answer' });
}
sub completed { note('turn/completed', threadId => $thread, turn => { id => $turn, status => $_[0] // 'completed', items => [] }) }

while (defined(my $in = take())) {
    my $method = $in->{method} // '';
    my $id = $in->{id};
    if ($method eq 'initialize') {
        out({ id => $id, result => { userAgent => 'stand-in/0.178.0', platformFamily => 'unix' } });
    } elsif ($method eq 'model/list') {
        out({ id => $id, result => { data => [
            { id => 'gpt-6.3-astra', model => 'gpt-6.3-astra', displayName => 'GPT-6.3-Astra', description => 'Our most capable', hidden => JSON::PP::false,
              supportedReasoningEfforts => [{ reasoningEffort => 'low' }, { reasoningEffort => 'medium' }, { reasoningEffort => 'high' }], defaultReasoningEffort => 'medium' } ] } });
    } elsif ($method eq 'thread/start' || $method eq 'thread/resume') {
        $thread = $in->{params}{threadId} // sprintf('01a27f80-72f5-71e3-adb7-%012x', $$);
        logged('thread', $method, $thread);
        out({ id => $id, result => { thread => { id => $thread, status => { type => 'idle' }, turns => [] }, model => 'gpt-6.3-astra' } });
        note('thread/started', thread => { id => $thread });
    } elsif ($method eq 'turn/start') {
        $turn = sprintf('turn-%d', ++$n);
        my $text = join '', map { $_->{text} // '' } @{ $in->{params}{input} };
        logged('turn', $text);
        out({ id => $id, result => { turn => { id => $turn, status => 'inProgress', items => [] } } });
        note('turn/started', threadId => $thread, turn => { id => $turn, status => 'inProgress' });
        my ($word) = $text =~ /^(\S+)/;
        $word //= '';
        exit 4 if $word eq 'unsure';
        note('item/started', threadId => $thread, turnId => $turn, item => { type => 'userMessage', id => "u$n", clientId => $in->{params}{clientUserMessageId}, content => $in->{params}{input} });
        exit 3 if $word eq 'die';
        if ($word eq 'approve') {
            note('item/started', threadId => $thread, turnId => $turn, item => { type => 'commandExecution', id => 'cmd1', command => 'cargo bench', status => 'inProgress' });
            my $answer = ask('item/commandExecution/requestApproval', itemId => 'cmd1', command => 'cargo bench', cwd => '/', reason => 'To measure it', startedAtMs => 1);
            note('item/commandExecution/outputDelta', threadId => $thread, turnId => $turn, itemId => 'cmd1', delta => "bench ok\n") if $answer->{decision} =~ /^accept/;
            note('item/completed', threadId => $thread, turnId => $turn, item => { type => 'commandExecution', id => 'cmd1', command => 'cargo bench',
                status => ($answer->{decision} =~ /^accept/ ? 'completed' : 'declined'), aggregatedOutput => ($answer->{decision} =~ /^accept/ ? "bench ok\n" : ''), exitCode => 0, durationMs => 1200 });
            agent_message('Finished.');
            completed();
        } elsif ($word eq 'question') {
            my $answer = ask('item/tool/requestUserInput', itemId => 'q1', isBlocking => JSON::PP::true,
                questions => [{ id => 'color', header => 'Color', question => 'Which color?', isOther => JSON::PP::true, options => [{ label => 'Red', description => 'Warm' }, { label => 'Blue', description => 'Cold' }] }]);
            agent_message('Answers: ' . JSON::PP->new->canonical->encode($answer->{answers}));
            completed();
        } elsif ($word eq 'edit') {
            my $change = { type => 'fileChange', id => 'fc1', status => 'inProgress', changes => [{ path => "$ENV{PWD}/src/a.rs", kind => { type => 'update' }, diff => "@@ -1 +1 @@\n-a\n+b" }] };
            note('item/started', threadId => $thread, turnId => $turn, item => $change);
            my $answer = ask('item/fileChange/requestApproval', itemId => 'fc1', startedAtMs => 1);
            note('item/completed', threadId => $thread, turnId => $turn, item => { %$change, status => 'completed' });
            completed();
        } elsif ($word eq 'wait') {
            note('item/started', threadId => $thread, turnId => $turn, item => { type => 'agentMessage', id => 'w1', text => '' });
            note('item/agentMessage/delta', threadId => $thread, turnId => $turn, itemId => 'w1', delta => 'Working');
            while (defined(my $next = take())) {
                my $m = $next->{method} // '';
                if ($m eq 'turn/steer') {
                    logged('steer', $next->{params}{expectedTurnId}, $next->{params}{input}[0]{text});
                    out({ id => $next->{id}, result => { turnId => $turn } });
                    note('item/started', threadId => $thread, turnId => $turn, item => { type => 'userMessage', id => 's1', clientId => $next->{params}{clientUserMessageId}, content => $next->{params}{input} });
                } elsif ($m eq 'turn/interrupt') {
                    logged('interrupt', $next->{params}{turnId});
                    out({ id => $next->{id}, result => {} });
                    completed('interrupted');
                    last;
                }
            }
        } else {
            agent_message("You said: $text");
            note('thread/tokenUsage/updated', threadId => $thread, turnId => $turn, tokenUsage => { last => { totalTokens => 1234 }, total => { totalTokens => 99999 }, modelContextWindow => 272000 });
            completed();
        }
    } elsif (defined $id && $method ne '') {
        out({ id => $id, result => {} });
    }
}
logged('stdin ended');
