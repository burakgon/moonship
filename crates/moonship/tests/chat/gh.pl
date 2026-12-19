#!/usr/bin/perl
# A stand-in for GitHub's CLI with three issues of one repository: it signs
# in as "mira", answers the GraphQL queries Moonship sends for issues, and
# keeps what is done to them in $HOME/gh.
use strict;
use warnings;

my $dir = "$ENV{HOME}/gh";
mkdir $dir unless -d $dir;
open(my $log, '>>', "$dir/log") or die;
print $log join(' ', @ARGV), "\n";

exit 0 if @ARGV >= 2 && $ARGV[0] eq 'auth' && $ARGV[1] eq 'status';
exit 4 unless @ARGV >= 2 && $ARGV[0] eq 'api' && $ARGV[1] eq 'graphql';
local $/;
my $in = <STDIN>;
print $log $in, "\n";

sub esc { my $t = shift; $t =~ s/\\/\\\\/g; $t =~ s/"/\\"/g; $t =~ s/\n/\\n/g; $t =~ s/[\x00-\x1f]//g; return $t; }
sub slurp { my $f = "$dir/" . shift; return '' unless -f $f; open(my $h, '<', $f) or return ''; local $/; my $t = <$h>; return $t; }
sub put { my ($f, $t) = @_; open(my $h, '>', "$dir/$f") or die; print $h $t; }
sub add { my ($f, $t) = @_; open(my $h, '>>', "$dir/$f") or die; print $h $t; }

my %issues = (
  41 => ['Checkout button does nothing on Safari', 'dana', "On Safari 18 the **Pay** button on the checkout page does nothing.\n\nSteps:\n1. Add a shirt to the cart\n2. Press Pay\n\nThe console says `TypeError: undefined is not a function`.", 'bug', 2, '<p>On Safari</p><img src="https://private-user-images.githubusercontent.com/1/checkout.jpg?jwt=lab" alt="checkout">'],
  38 => ['Show the delivery date before payment', 'mira', "People ask when their order arrives. Show the date on the cart page.", 'feature', 0, ''],
  35 => ['Images load slowly on the product list', 'omar', "The product list loads every image at full size. Use the thumbnails.", 'performance', 1, ''],
);
my @order = (41, 38, 35);
for my $i (1 .. (slurp('made') || 0)) { $issues{100 + $i} = [slurp("new-$i"), 'mira', slurp("body-$i"), '', 0, '']; unshift @order, 100 + $i; }
my %labels = (bug => 'd73a4a', feature => 'a2eeef', performance => 'fbca04', 'good first issue' => '7057ff');
my $labels = join(',', map { sprintf('{"id":"L_%s","name":"%s","color":"%s"}', $_ =~ s/ /_/gr, $_, $labels{$_}) } sort keys %labels);

sub state { my $n = shift; return -f "$dir/closed-$n" ? 'CLOSED' : 'OPEN'; }
sub labels_of { my $n = shift; my $extra = slurp("labels-$n"); my @l = grep { length } ($issues{$n}[3], split /\n/, $extra); my %off = map { $_ => 1 } grep { length } split /\n/, slurp("unlabels-$n"); return grep { !$off{$_} } @l; }
sub assignees { my $n = shift; return -f "$dir/assigned-$n" ? '{"login":"mira"}' : ''; }
sub comments { my $n = shift; my @c; push @c, sprintf('{"author":{"login":"omar"},"createdAt":"2026-12-17T09:%02d:00Z","body":"I see it too, on an iPad.","bodyHTML":"<p>I see it too.</p>"}', $_) for 1 .. $issues{$n}[4]; for my $line (grep { length } split /\n/, slurp("comments-$n")) { push @c, sprintf('{"author":{"login":"mira"},"createdAt":"2026-12-18T21:00:00Z","body":"%s","bodyHTML":""}', $line); } return @c; }
sub node {
  my ($n, $full) = @_;
  my ($title, $author, $body, $label, $count, $html) = @{$issues{$n}};
  my $l = join(',', map { sprintf('{"id":"L_%s","name":"%s","color":"%s"}', $_ =~ s/ /_/gr, $_, $labels{$_} // '888888') } labels_of($n));
  my @c = comments($n);
  my $base = sprintf('"number":%d,"title":"%s","state":"%s","url":"https://github.com/shop-co/shop/issues/%d","createdAt":"2026-12-1%dT10:00:00Z","updatedAt":"2026-12-18T10:00:00Z","author":{"login":"%s"},"labels":{"nodes":[%s]},"assignees":{"nodes":[%s]},"milestone":%s', $n, esc($title), state($n), $n, $n % 7, $author, $l, assignees($n), $n == 41 ? '{"title":"December release"}' : 'null');
  return "{$base,\"comments\":{\"totalCount\":" . scalar(@c) . "}}" unless $full;
  my $why = state($n) eq 'CLOSED' ? '"' . (slurp("closed-$n") || 'COMPLETED') . '"' : 'null';
  return sprintf('{"id":"I_%d",%s,"stateReason":%s,"body":"%s","bodyHTML":"%s","comments":{"totalCount":%d,"nodes":[%s]}}', $n, $base, $why, esc($body), esc($html), scalar(@c), join(',', @c));
}

if ($in =~ /search\(type:ISSUE/) {
  my ($q) = $in =~ /"q":"((?:[^"\\]|\\.)*)"/;
  my @shown = grep { $q !~ /is:(open|closed)/ || ($q =~ /is:closed/ ? state($_) eq 'CLOSED' : state($_) eq 'OPEN') } @order;
  @shown = grep { $issues{$_}[1] eq 'mira' } @shown if $q =~ /author:\@me/;
  @shown = grep { -f "$dir/assigned-$_" } @shown if $q =~ /assignee:\@me/;
  if ($q =~ /label:\\"([^\\]+)\\"/) { my $want = $1; @shown = grep { my $n = $_; grep { $_ eq $want } labels_of($n) } @shown; }
  printf('{"data":{"viewer":{"login":"mira"},"repository":{"labels":{"nodes":[%s]},"milestones":{"nodes":[{"title":"December release"}]}},"search":{"issueCount":%d,"nodes":[%s]}}}', $labels, scalar(@shown), join(',', map { node($_, 0) } @shown));
} elsif ($in =~ /issue\(number:\$n\)/) {
  my ($n) = $in =~ /"n":(\d+)/;
  if (!exists $issues{$n}) { print '{"data":{"viewer":{"login":"mira","id":"U_mira"},"repository":{"id":"R_shop","issue":null,"labels":{"nodes":[]}}}}'; exit 0; }
  printf('{"data":{"viewer":{"login":"mira","id":"U_mira"},"repository":{"id":"R_shop","issue":%s,"labels":{"nodes":[%s]}}}}', node($n, 1), $labels);
} elsif ($in =~ /addComment/) {
  my ($id) = $in =~ /"subjectId":"I_(\d+)"/; my ($body) = $in =~ /"body":"((?:[^"\\]|\\.)*)"/;
  add("comments-$id", "$body\n"); print '{"data":{"addComment":{"clientMutationId":null}}}';
} elsif ($in =~ /closeIssue/) {
  my ($id) = $in =~ /"issueId":"I_(\d+)"/; my ($why) = $in =~ /"stateReason":"(\w+)"/; put("closed-$id", $why // 'COMPLETED'); print '{"data":{"closeIssue":{"clientMutationId":null}}}';
} elsif ($in =~ /reopenIssue/) {
  my ($id) = $in =~ /"issueId":"I_(\d+)"/; unlink "$dir/closed-$id"; print '{"data":{"reopenIssue":{"clientMutationId":null}}}';
} elsif ($in =~ /addAssignees/) {
  my ($id) = $in =~ /"assignableId":"I_(\d+)"/; put("assigned-$id", ''); print '{"data":{}}';
} elsif ($in =~ /removeAssignees/) {
  my ($id) = $in =~ /"assignableId":"I_(\d+)"/; unlink "$dir/assigned-$id"; print '{"data":{}}';
} elsif ($in =~ /(add|remove)LabelsToLabelable|removeLabelsFromLabelable/) {
  my ($id) = $in =~ /"labelableId":"I_(\d+)"/; my ($label) = $in =~ /"labelIds":\["L_([^"]+)"/; $label =~ s/_/ /g;
  if ($in =~ /addLabels/) { add("labels-$id", "$label\n"); } else { add("unlabels-$id", "$label\n"); }
  print '{"data":{}}';
} elsif ($in =~ /createIssue/) {
  my $made = (slurp('made') || 0) + 1; put('made', $made);
  my ($title) = $in =~ /"title":"((?:[^"\\]|\\.)*)"/;
  add("new-$made", $title);
  my ($body) = $in =~ /"body":"((?:[^"\\]|\\.)*)"/; add("body-$made", $body // '');
  printf('{"data":{"createIssue":{"issue":{"number":%d,"url":"https://github.com/shop-co/shop/issues/%d"}}}}', 100 + $made, 100 + $made);
} elsif ($in =~ /repository\(owner:\$owner,name:\$name\)\{id\}/) {
  print '{"data":{"repository":{"id":"R_shop"}}}';
} else {
  print '{"errors":[{"message":"the stand-in does not know this query"}]}';
}
