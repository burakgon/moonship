#!/usr/bin/perl
# A stand-in for Codex's program with a list of servers of its own: `app-server` changes config.toml as Codex 0.180
# does, by its tables and with every comment kept, and `--version` tells its version. Started with other words it writes
# them down, with its environment, and shows that it runs; asked for its last message in a file, it leaves one there.
# Files in HOME make it another Codex: codex-version is the one
# it says it is, codex-loses has it lose a comment as it writes, codex-ends has it end before it does, and codex-late has
# somebody save the file, once, as it is about to read it. With codex-meets another program saves it, too: the first
# line says when, `before` or `after` this one's change or `always` before it, and how, `renamed` for a file of its own in
# the place, `written` for into this one, or `stale` for one that had read it before the change; the rest is what it adds.
# codex.asked is what its server was asked, a line each, by its process.
use strict;
use warnings;
use JSON::PP;
$| = 1;
my $json = JSON::PP->new->canonical->utf8;
my $home = $ENV{CODEX_HOME} // "$ENV{HOME}/.codex";
my $file = "$home/config.toml";
sub read_all { open my $in, '<', $_[0] or return; local $/; return scalar <$in> }
if ("@ARGV" eq '--version') { my $says = read_all("$ENV{HOME}/codex-version") // '0.180.0'; chomp $says; print "codex-cli $says\n"; exit 0 }
if (!@ARGV || $ARGV[0] ne 'app-server') {
    open my $words, '>', "$ENV{HOME}/codex.words" or die; print $words map { "$_\n" } @ARGV; close $words;
    open my $around, '>', "$ENV{HOME}/codex.environment" or die; print $around map { "$_=$ENV{$_}\n" } sort keys %ENV; close $around;
    my ($last) = map { $ARGV[$_ + 1] } grep { $ARGV[$_] eq '--output-last-message' } 0 .. $#ARGV;
    if (defined $last) { open my $says, '>', $last or die; print $says "Say what changed\n"; close $says }
    print "STARTED\n";
    # A question comes whole by its input.
    if (@ARGV && $ARGV[0] eq 'exec') { 1 while <STDIN> } else { <STDIN> }
    exit 0;
}
# It is of what the settings say, not of the comments beside them.
sub version { return 'sha256:' . unpack('%32C*', join '', grep { !/^\s*(#|$)/ } split /^/, read_all($file) // '') }
sub toml { my ($value) = @_; return ref $value eq 'ARRAY' ? '[' . join(', ', map { toml($_) } @$value) . ']' : JSON::PP->new->allow_nonref->encode($value) }
sub change {
    my ($edit) = @_;
    my (undef, $name, $key) = split /\./, $edit->{keyPath}, 3;
    my ($value, @lines) = ($edit->{value}, split /^/, read_all($file) // '');
    my @of = grep { $lines[$_] =~ /^\[mcp_servers\.\Q$name\E[\].]/ } 0 .. $#lines;
    my $after = sub { my ($at) = @_; my ($next) = grep { $lines[$_] =~ /^\[/ } $at + 1 .. $#lines; $next //= @lines; $next-- while $lines[$next - 1] =~ /^\s*(#|$)/; return $next };
    if (defined $key) {
        my $end = $after->($of[0]);
        my ($at) = grep { $lines[$_] =~ /^\Q$key\E\s*=/ } $of[0] .. $end - 1;
        my @line = defined $value ? "$key = " . toml($value) . "\n" : ();
        splice @lines, $at // $end, defined $at ? 1 : 0, @line;
    } else {
        for my $at (reverse @of) {
            my $from = $at > 0 && $lines[$at - 1] =~ /^\s*$/ ? $at - 1 : $at;
            splice @lines, $from, $after->($at) - $from;
        }
        push @lines, @lines ? "\n" : (), "[mcp_servers.$name]\n", map { "$_ = " . toml($value->{$_}) . "\n" } sort keys %$value if defined $value;
    }
    @lines = grep { !/^#/ } @lines if -e "$ENV{HOME}/codex-loses";
    open my $out, '>', "$file.new" or die "$file: $!"; print $out @lines; close $out;
    chmod 0600, "$file.new";
    rename "$file.new", $file or die;
}
sub meets {
    my ($now, $was) = @_;
    my ($when, $how, $more) = (read_all("$ENV{HOME}/codex-meets") // return) =~ /^(\S+) (\S+)\n(.*)/s;
    return if $when ne $now && "$when $now" ne 'always before';
    unlink "$ENV{HOME}/codex-meets" if $when ne 'always';
    my $text = ($how eq 'stale' ? $was : read_all($file)) . $more;
    my $to = $how eq 'written' ? $file : "$file.theirs";
    open my $out, '>', $to or die; print $out $text; close $out;
    rename $to, $file or die if $to ne $file;
}
open my $asked, '>>', "$ENV{HOME}/codex.asked" or die;
$asked->autoflush;
while (my $line = <STDIN>) {
    my $said = $json->decode($line);
    my ($method, $params, $result, $error) = ($said->{method} // '', $said->{params}, {});
    print $asked "$$ $method\n";
    next if !defined $said->{id};
    exit 1 if $method eq 'config/batchWrite' && -e "$ENV{HOME}/codex-ends";
    if ($method eq 'config/read') {
        if (unlink "$ENV{HOME}/codex-late") { open my $late, '>>', $file or die; print $late "# Saved meanwhile\n"; close $late }
        # As where a profile has a file of its own beside the usual one.
        (my $profile = $file) =~ s/config\.toml$/work.config.toml/;
        $result = { config => {}, origins => {}, layers => [{ name => { type => 'user', file => $profile, profile => 'work' }, version => 'sha256:1', config => {} }, { name => { type => 'user', file => $file }, version => version(), config => {} }, { name => { type => 'system', file => '/etc/codex/config.toml' }, version => 'sha256:0', config => {} }] };
    } elsif ($method eq 'config/batchWrite') {
        my $was = read_all($file);
        meets('before', $was);
        if ($params->{filePath} ne $file) { $error = 'Only writes to the user config are allowed' }
        elsif ($params->{expectedVersion} ne version()) { $error = 'Configuration was modified since last read. Fetch latest version and retry.' }
        else {
            change($_) for @{ $params->{edits} };
            $result = { status => 'ok', version => version(), filePath => $file, overriddenMetadata => undef };
            meets('after', $was);
        }
    }
    print $json->encode({ id => $said->{id}, $error ? (error => { code => -32600, message => $error }) : (result => $result) }), "\n";
}
