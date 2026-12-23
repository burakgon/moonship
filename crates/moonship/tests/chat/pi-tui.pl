#!/usr/bin/perl
# A stand-in for Pi's own program in a Terminal, as `pi` typed into a shell: it tells how its
# conversation is resumed (OSC 7577, `pi --session ID`) and when it works (OSC 7501), draws its
# prompt between two rules across the screen, takes a paste in brackets and Return, and writes
# each message and answer to its file of the conversation as Pi does (docs/session-format.md).
use strict;
use warnings;
use Cwd qw(getcwd);
use JSON::PP;
use MIME::Base64 qw(encode_base64);
use POSIX ();
use Time::HiRes ();
$| = 1;
my $json = JSON::PP->new->canonical->utf8;
my $id = '0197a4c2-5b1e-7c3d-8e4f-a0b1c2d3e4f6';
for my $at (0 .. $#ARGV - 1) {
    $id = $ARGV[$at + 1] if $ARGV[$at] eq '--session' || $ARGV[$at] eq '--session-id';
}
my $folder = getcwd();
(my $safe = $folder) =~ s{^/}{};
$safe =~ s{[/\\:]}{-}g;
my $dir = "$ENV{HOME}/.pi/agent/sessions/--$safe--";
system('mkdir', '-p', $dir);
my $file = "$dir/2026-12-19T09-00-00-000Z_$id.jsonl";
my $n = 0;
# Whether an agent's files were kept since second $_[0], as the Core's program keeps them once a turn begins. A real
# agent has an answer to wait for before it changes one; a stand-in waits for this, however busy the computer is.
sub files_kept { my $all = ($ENV{XDG_STATE_HOME} // "$ENV{HOME}/.local/state") . '/moonship/chats/files'; grep { ((Time::HiRes::stat($_))[9] // 0) >= $_[0] } glob("\"$all\"/*.json") }
sub entry {
    my ($entry) = @_;
    my $new = !-e $file;
    open my $out, '>>', $file or return;
    print $out $json->encode({ type => 'session', version => 3, id => $id, timestamp => '2026-12-19T09:00:00.000Z', cwd => $folder }), "\n" if $new;
    $n++;
    print $out $json->encode({ id => sprintf('t%07d', $n), timestamp => '2026-12-19T09:00:01.000Z', %$entry }), "\n";
    close $out;
}
sub b64 { my $s = encode_base64($_[0], ''); return $s }
# Tells the Terminal how its conversation is resumed, when it may.
sub report {
    return unless defined $ENV{OSC7577_TOKEN};
    require Digest::SHA;
    my $body = "pid=$$:time=" . time . ':argv=' . join(',', b64('pi'), b64('--session'), b64($id)) . ':cwd=' . b64($folder);
    print "\e]7577;$body:mac=" . Digest::SHA::sha256_hex("$body:$ENV{OSC7577_TOKEN}") . "\e\\";
}
sub status { print "\e]7501;state=$_[0]:app=pi\e\\" }
my ($editor, $last) = ('', '');
sub draw {
    print "\e[H\e[2J";
    print " pi stand-in\r\n";
    print " $last\r\n" if $last ne '';
    print '─' x 60, "\r\n";
    print " $editor\r\n";
    print '─' x 60, "\r\n";
}
entry({ type => 'session_info', name => '' }) if !-e $file;
system('stty', 'raw', '-echo');
print "\e[?2004h";
report();
draw();
my $pasting = 0;
my $in = '';
while (sysread(STDIN, my $byte, 1)) {
    $in .= $byte;
    if ($in =~ /\e\[200~$/) { $pasting = 1; $in = ''; next }
    if ($in =~ /^(.*)\e\[201~$/s) { $editor .= $1; $pasting = 0; $in = ''; draw(); next }
    next if $pasting || $in =~ /^\e/ && length($in) < 6 && $in !~ /^\e[^\[]/;
    if ($in eq "\r") {
        $in = '';
        next if $editor eq '';
        my $text = $editor;
        $editor = '';
        # As Pi's prompt: all of a trimmed text that begins with ! is one
        # command (interactive-mode.js). Told where it ran, not run.
        (my $trimmed = $text) =~ s/^\s+|\s+$//g;
        # A new conversation, as /new begins one: in a file of its own, told.
        if ($trimmed eq '/new') {
            $id = sprintf('0197a4c2-5b1e-7c3d-8e4f-%012x', $$ * 1000 + time % 1000);
            $file = "$dir/2026-12-19T09-10-00-000Z_$id.jsonl";
            $n = 0;
            entry({ type => 'session_info', name => '' });
            report();
            $last = 'a new conversation';
            draw();
            next;
        }
        if ($trimmed =~ /^!!?(.*)$/s) {
            (my $command = $1) =~ s/^\s+|\s+$//g;
            if ($command ne '') {
                open my $ran, '>>', "$ENV{HOME}/pi-ran" or die;
                print $ran "$command\n";
                close $ran;
                draw();
                next;
            }
        }
        # Told `ask`, it asks something, as an extension's confirm does,
        # until the next line.
        if ($text eq 'ask') {
            status('blocked');
            $last = 'Allow it?';
            draw();
            next;
        }
        # A turn that writes a file of its folder, at the times it does; while
        # `holds` is in its home it goes on.
        if ($text =~ /^writes (\S+) (.+)$/) {
            my ($path, $words, $since) = ($1, $2, Time::HiRes::time());
            my $now = sub { my $t = Time::HiRes::time(); POSIX::strftime('%Y-%m-%dT%H:%M:%S', gmtime $t) . sprintf '.%03dZ', ($t - int $t) * 1000 };
            status('working');
            entry({ type => 'message', timestamp => $now->(), message => { role => 'user', content => [{ type => 'text', text => $text }] } });
            select(undef, undef, undef, 0.4);
            select(undef, undef, undef, 0.05) until files_kept($since) || Time::HiRes::time() > $since + 1.5;
            { open my $to, '>', $path or die "$path: $!"; print $to "$words\n" }
            select(undef, undef, undef, 0.1);
            select(undef, undef, undef, 0.05) while -e "$ENV{HOME}/holds";
            $last = "wrote $words";
            entry({ type => 'message', timestamp => $now->(), message => { role => 'assistant', content => [{ type => 'text', text => $last }], stopReason => 'stop', provider => 'stand', model => 'neon' } });
            status('done');
            draw();
            next;
        }
        status('working');
        entry({ type => 'message', message => { role => 'user', content => [{ type => 'text', text => $text }] } });
        select(undef, undef, undef, -e "$ENV{HOME}/pi-quick" ? 0.002 : 0.2);
        entry({ type => 'message', message => { role => 'assistant', content => [{ type => 'text', text => "You said: $text" }], stopReason => 'stop', provider => 'stand', model => 'neon' } });
        $last = "You said: $text";
        status('done');
        draw();
        next;
    }
    $editor .= $in if $in !~ /^\e/;
    $in = '';
    draw();
}
