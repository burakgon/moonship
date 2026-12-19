#!/usr/bin/perl
# A Core of before 0.29 between a chat and the Core at $ARGV[1], listening at
# $ARGV[0]: every frame goes through both ways, but `Held` (tag 66), which
# v0.28.0 answers as a request it does not know ("malformed request"),
# keeping the connection.
use strict;
use warnings;
use IO::Select;
use IO::Socket::UNIX;
use Socket qw(SOCK_STREAM);
my ($listen, $core) = @ARGV;
unlink $listen;
my $server = IO::Socket::UNIX->new(Type => SOCK_STREAM, Local => $listen, Listen => 16) or die "listen: $!";
$SIG{CHLD} = 'IGNORE';
while (1) {
    my $client = $server->accept or next;
    my $pid = fork() // die "fork: $!";
    if ($pid) { close $client; next }
    close $server;
    my $up = IO::Socket::UNIX->new(Type => SOCK_STREAM, Peer => $core) or exit 1;
    my $ready = IO::Select->new($client, $up);
    my $asked = '';
    while (1) {
        for my $from ($ready->can_read) {
            my $n = sysread $from, my $bytes, 65536;
            exit 0 unless $n;
            if ($from == $up) { syswrite $client, $bytes; next }
            $asked .= $bytes;
            while (length $asked >= 4) {
                my $len = unpack 'V', $asked;
                last if length $asked < 4 + $len;
                my $frame = substr $asked, 0, 4 + $len, '';
                if ($len >= 1 && ord(substr $frame, 4, 1) == 66) {
                    my $reason = 'malformed request';
                    my $failed = pack('C', 4) . pack('V', length $reason) . $reason;
                    syswrite $client, pack('V', length $failed) . $failed;
                } else {
                    syswrite $up, $frame;
                }
            }
        }
    }
}
