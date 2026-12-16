#!/usr/bin/perl
# A stand-in for `pi --mode rpc`: JSON lines as T3's and Orca's readings of Pi tell them.
use strict;
use warnings;
use JSON::PP;
$| = 1;
my $json = JSON::PP->new->canonical->utf8;
sub logged { open my $log, '>>', "$ENV{HOME}/pi.log" or return; print $log "@_\n"; close $log }
logged('argv', @ARGV);
sub out { print $json->encode($_[0]), "\n" }
my $file = "$ENV{HOME}/pi-session-$$.jsonl";
while (my $line = <STDIN>) {
    my $in = $json->decode($line);
    my $type = $in->{type} // '';
    if ($type eq 'get_state') {
        out({ type => 'response', id => $in->{id}, command => 'get_state', success => JSON::PP::true, data => { sessionFile => $file } });
    } elsif ($type eq 'prompt') {
        logged('prompt', $in->{message}, $in->{streamingBehavior} // '');
        out({ type => 'response', id => $in->{id}, command => 'prompt', success => JSON::PP::true });
        next if ($in->{streamingBehavior} // '') eq 'steer';
        out({ type => 'agent_start' });
        if ($in->{message} =~ /^tool/) {
            out({ type => 'tool_execution_start', toolCallId => 't1', toolName => 'bash', args => { command => 'ls' } });
            out({ type => 'tool_execution_end', toolCallId => 't1', toolName => 'bash', result => { content => [{ type => 'text', text => "a.rs\n" }] }, isError => JSON::PP::false });
        }
        if ($in->{message} =~ /^wait/) {
            out({ type => 'message_update', assistantMessageEvent => { type => 'text_delta', delta => 'Working' } });
            while (my $next = <STDIN>) {
                my $n = $json->decode($next);
                logged('got', $n->{type});
                if ($n->{type} eq 'abort') { out({ type => 'agent_end', messages => [] }); last }
            }
            next;
        }
        out({ type => 'message_update', assistantMessageEvent => { type => 'text_delta', delta => "You said: " } });
        out({ type => 'message_update', assistantMessageEvent => { type => 'text_delta', delta => $in->{message} } });
        out({ type => 'agent_end', messages => [] });
    } else {
        out({ type => 'response', id => $in->{id}, command => $type, success => JSON::PP::true });
    }
}
