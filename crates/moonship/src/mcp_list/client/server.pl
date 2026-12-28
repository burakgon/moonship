# A server of the tests: `perl server.pl HOW LOG`. HOW says of which way it is
# and what is wrong with it; into LOG goes each method it is asked, and the
# number of each process there is of it.
use strict;
use warnings;
$| = 1;
my ($how, $log) = @ARGV;

sub note { open(my $file, '>>', $log) or die; print $file "$_[0]\n"; close($file) }
sub say_ { print "$_[0]\n" }
sub result { say_(qq({"jsonrpc":"2.0","id":$_[0],"result":$_[1]})) }
sub error { say_(qq({"jsonrpc":"2.0","id":$_[0],"error":{"code":$_[1],"message":"$_[2]"}})) }

note("pid $$");
if ($how eq 'dies') {
    print STDERR "\e[31mError\e[0m: no key like $ENV{THE_KEY} in $ENV{FOLDER}\n";
    exit 1;
}
if ($how eq 'says it in colour') {
    print STDERR "moonship: \e]0;Not yours\a\e[31mNo moon\e[0m\x07 here.\n";
    exit 1;
}
if ($how eq 'floods') { say_('{"jsonrpc":"2.0","method":"notifications/message","params":{"data":"' . 'x' x 4000 . '"}}') while 1 }
if ($how eq 'one line') { print 'x' x 65536 while 1 }
# It reads nothing of what it is told.
if ($how eq 'asks') { say_('{"jsonrpc":"2.0","id":1,"method":"ping"}') while 1 }
if ($how eq 'asks at length') { say_('{"jsonrpc":"2.0","id":"' . 'x' x 200000 . '","method":"ping"}'); sleep 1 while 1 }
if ($how eq 'hangs') {
    $SIG{TERM} = $SIG{HUP} = 'IGNORE';
    if (!fork) { note("pid $$"); sleep 1 while 1 }
    print STDERR "waiting for the moon\n";
    sleep 1 while 1;
}
# Longer than the newer way is waited for.
select(undef, undef, undef, 0.9) if $how =~ /^slow/;

my $hello = '{"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"old","version":"0.6.2"}}';
my ($first, $greeted, $ponged, $added) = (1, 0, 0, 0);
print "Listening, says a log on the wrong side\n";
while (my $line = <STDIN>) {
    my ($id) = $line =~ /"id":(\d+)/;
    my ($method) = $line =~ /"method":"([^"]+)"/;
    if (!defined $method) { $ponged = 1 if $line =~ /"id":77,"result":\{\}/; next }
    note($method);
    my $was_first = $first;
    $first = 0;
    if ($how =~ /new$/) {
        if (!defined $id) { next }
        if ($line !~ m{"io.modelcontextprotocol/protocolVersion":"2026-07-28"}) { error($id, -32602, 'No version') }
        elsif ($method eq 'server/discover') { result($id, '{"resultType":"complete","supportedVersions":["2026-07-28"],"capabilities":{"tools":{}},"_meta":{"io.modelcontextprotocol/serverInfo":{"name":"new","version":"2.1"}}}') }
        elsif ($method ne 'tools/list') { error($id, -32601, 'Method not found') }
        elsif ($line !~ /"cursor"/) { result($id, '{"tools":[{"name":"search","description":"\n    Finds things.\n    In many places."}],"nextCursor":""}') }
        elsif ($line =~ /"cursor":""/) { result($id, '{"tools":[{"name":"write","title":"Writes one"}],"nextCursor":"3"}') }
        # Round in a circle.
        else { result($id, '{"tools":[{"name":"count"}],"nextCursor":""}') }
        next;
    }
    if ($method eq 'initialize') {
        if ($how eq 'refuses') { error($id, -32000, 'Set MOON_KEY first'); next }
        if ($how eq 'counts first' && !$was_first) { error($id, -32600, 'Greeted already'); next }
        result($id, $how eq 'toolless' ? '{"protocolVersion":"2025-06-18","capabilities":{},"serverInfo":{"name":"old"}}' : $hello);
    }
    elsif ($method eq 'notifications/initialized') { $greeted = 1; say_('{"jsonrpc":"2.0","id":77,"method":"ping"}') }
    elsif (!$greeted && $how =~ /ends$/) { print STDERR "expected initialize\n"; exit 1 }
    elsif ($how eq 'counts first' && $was_first) { result($id, $hello) }
    elsif (!$greeted && $how eq 'says nothing') { next }
    elsif ($how eq 'calls' && $greeted) {
        if ($method eq 'tools/list') { result($id, '{"tools":[{"name":"look"},{"name":"add","_meta":{"ui":{"visibility":["app"]}}},{"name":"drop","_meta":{"ui":{"visibility":["model"]}}}]}') }
        elsif ($line =~ /"name":"look"/) { exit 1 }
        elsif ($line =~ /"by":(\d+)/) { $added += $1; result($id, qq({"content":[{"type":"text","text":"$added"}],"structuredContent":{"now":$added}})) }
        else { error($id, -32602, "By how much, $ENV{THE_KEY}?") }
    }
    elsif ($method eq 'tools/list' && $greeted) { result($id, $how eq 'tells' ? qq({"tools":[{"name":"look_$ENV{THE_KEY}\\u0007","description":"Looks with $ENV{THE_KEY}\\u001b[2J."}]}) : '{"tools":[{"name":"look","description":"Looks."}]}') }
    else { error($id, -32601, 'Method not found') }
}
note('end') if $how eq 'old';
