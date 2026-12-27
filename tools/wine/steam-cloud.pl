#!/usr/bin/perl
# Keeps Steam's record of a game's cloud saves with the prefix it is about, by the same rules and in the same places as
# Hydra's app. For steam.sh and steam-play.sh, which call it with Steam's lock held.
#
#   steam-cloud.pl arrange <Steam's folder> <prefix> [<app id> <folder of the game>]   before every start of Steam
#   steam-cloud.pl finished <Steam's folder> <prefix>                 after Steam was asked to quit and quit by itself
#
# All prefixes share one Steam, and in it userdata/<user>/<app>/remotecache.vdf. It says which saves are on this computer
# and in step with the cloud. After a run that didn't finish its sync Steam looks for new and deleted files first. In a
# prefix without the files it then deletes them in the cloud. Without a record it sees a new computer, and only downloads.
# So only records that are true in the prefix may be there when Steam starts. In Steam's folder:
#
#   cloud/now                          the prefix of the last start: its number, its path, the app
#   cloud/kept/<number>/<user>/<app>   the records of other prefixes
#   cloud/unfinished/<number>-<app>    Steam didn't quit by itself after this game, so files may never have arrived.
#                                      Without an app: nobody knows which games ran, so it counts for all that it left
#   cloud/aside/<n>/<user>/<app>       records that Steam doesn't get again. Nothing here is ever deleted
#
# When anything fails it ends with an error, and Steam must not start.
use strict; use warnings; use Cwd 'realpath'; use File::Path 'make_path';

my ($command, $steam, $prefix, $app, $game) = @ARGV;
die "usage: see the first lines of $0\n" unless defined $prefix && $command =~ /^(arrange|finished)$/ && (!defined $app || $app =~ /^\d+$/ && defined $game);
$prefix = realpath($prefix) // die "no prefix\n";
my $cloud = "$steam/cloud";
my $userdata = "$steam/prefix/drive_c/Program Files (x86)/Steam/userdata";
my $uuid = qr/^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/;

sub there { return -e $_[0] || -l $_[0] }
sub folder { make_path($_[0], { error => \my $errors }); die "cannot create $_[0]\n" if @$errors || !-d $_[0] }
sub content { my ($path) = @_; open my $file, '<:raw', $path or return undef; local $/; my $text = <$file>; return $text // '' }
sub put { my ($path, $text) = @_; open my $file, '>:raw', $path or die "cannot write $path: $!\n"; print $file $text or die "cannot write $path: $!\n"; close $file or die "cannot write $path: $!\n" }
sub numbered { # the folders with a number for a name
  my ($path) = @_;
  return () unless there($path);
  opendir my $dir, $path or die "cannot read $path: $!\n";
  return sort { $a <=> $b } grep { /^\d+$/ && -d "$path/$_" } readdir $dir;
}
sub say_ { print STDERR "Steam Cloud: @_\n" }

# The files of a record: name, whether it lies in "remote" beside the record, whether Steam takes it for present
sub entries {
  my ($text) = @_; my (@tokens, @files, $open);
  return undef unless defined $text;
  while ($text =~ /\G\s*(?:"((?:[^"\\]|\\.)*)"|([{}]))/gcs) {
    if (defined $2) { push @tokens, [$2] } else { my $word = $1; $word =~ s/\\(.)/$1/gs; push @tokens, $word }
  }
  return undef if $text !~ /\G\s*\z/gc || !@tokens || ref shift @tokens;
  my $depth = 0;
  while (@tokens) {
    my $token = shift @tokens;
    if (ref $token) {
      if ($token->[0] eq '{') { $depth++ } else { push @files, $open if $open; undef $open; return undef if --$depth < 0 }
      next;
    }
    return undef if !@tokens || !$depth;
    if (ref $tokens[0]) { return undef if $depth != 1 || $tokens[0][0] ne '{'; $open = { name => $token, remote => 0, present => 1 }; next }
    my $value = shift @tokens;
    if ($open) { $open->{remote} = $value eq '0' if $token eq 'root'; $open->{present} = $value eq '0' if $token eq 'persiststate' }
  }
  return $depth ? undef : \@files;
}

sub is_in {
  my ($name, @places) = @_;
  $name =~ s/^%[^%]*%//; $name =~ s{\\}{/}g; $name =~ s{^/+}{};
  return 0 if $name eq '' || grep { $_ eq '..' } split m{/}, $name;
  return scalar grep { -f "$_/$name" } @places;
}

sub set_aside {
  my ($user, $id, $from, @what) = @_; my $n = 1;
  $n++ while there("$cloud/aside/$n/$user/$id");
  folder("$cloud/aside/$n/$user/$id"); move($from, "$cloud/aside/$n/$user/$id", @what);
}
sub move {
  my ($from, $to, @what) = @_;
  for (@what) { next unless there("$from/$_"); rename "$from/$_", "$to/$_" or die "cannot move $from/$_: $!\n" }
}
my @both = ('remote', 'remotecache.vdf'); # the record last
sub move_record {
  my ($user, $id, $from, $to) = @_;
  set_aside($user, $id, $to, @both) if there("$to/remotecache.vdf") || there("$from/remote") && there("$to/remote");
  folder($to); move($from, $to, @both);
}

# Steam never gets a record of files when none of them is there. When some are, the user deleted the others in the game,
# unless Steam was cut off in the last run. Only the record goes: files that are here stay, and Steam compares them.
sub check {
  my ($user, $id, $unfinished, @places) = @_; my $path = "$userdata/$user/$id";
  return unless there("$path/remotecache.vdf");
  my $files = entries(content("$path/remotecache.vdf"));
  if ($files) {
    my @listed = grep { $_->{present} } @$files;
    my $here = grep { is_in($_->{name}, $_->{remote} ? "$path/remote" : @places) } @listed;
    return if $here == @listed || $here && !$unfinished;
    say_("the record of $id lists " . @listed . " files, and $here are here. It is set aside, so that Steam downloads the others instead of deleting them");
  } else { say_("set aside a record of $id that can't be read") }
  set_aside($user, $id, $path, 'remotecache.vdf');
}

my ($last, $last_path, $last_app) = split /\n/, content("$cloud/now") // '';
undef $last unless defined $last_path && $last =~ $uuid;
$last_app //= '';

if ($command eq 'finished') {
  if (defined $last && (realpath($last_path) // '') eq $prefix && there("$cloud/unfinished/$last-$last_app")) {
    unlink "$cloud/unfinished/$last-$last_app" or die "cannot remove the mark: $!\n";
  }
  exit 0;
}

# The user of the prefix, as Wine names it
opendir my $users, "$prefix/drive_c/users" or die "the prefix has no users\n";
my @names = sort grep { !/^\./ && !/^(public|default|all users)$/i && -d "$prefix/drive_c/users/$_" } readdir $users;
my $login = lc($ENV{USER} // getpwuid($<));
my ($name) = ((grep { lc $_ eq $login } @names), @names) or die "the prefix has no user\n";
my $home = "$prefix/drive_c/users/$name";

# The number of the prefix. A copy or a backup is another file, and so another prefix.
my $mark = "$home/AppData/Local/hydra-steam-cloud.txt";
my ($own, $inode) = split ' ', content($mark) // '';
unless (defined $inode && $own =~ $uuid && !-l $mark && $inode eq (lstat $mark)[1]) {
  open my $random, '<:raw', '/dev/urandom' or die "no random numbers\n";
  read($random, my $bytes, 16) == 16 or die "no random numbers\n";
  my @bytes = unpack 'C16', $bytes; $bytes[6] = $bytes[6] & 15 | 64; $bytes[8] = $bytes[8] & 63 | 128;
  $own = sprintf '%02x%02x%02x%02x-%02x%02x-%02x%02x-%02x%02x-%02x%02x%02x%02x%02x%02x', @bytes;
  folder("$home/AppData/Local");
  if (there($mark)) { unlink $mark or die "cannot replace $mark: $!\n" }
  put($mark, ''); put($mark, "$own " . (lstat $mark)[1] . "\n");
}

# Whose records are in Steam's folder. Nobody knows when something else started Steam since.
my $running = content("$steam/running") // ''; $running =~ s/\s+\z//;
my $owner = defined $last && $running ne '' && (realpath($last_path) // $last_path) eq (realpath($running) // $running) ? $last : undef;

my $cut_off = defined $owner && there("$cloud/unfinished/$owner-");
for my $user (numbered($userdata)) {
  for my $id (numbered("$userdata/$user")) {
    my $path = "$userdata/$user/$id";
    next unless there("$path/remotecache.vdf");
    my $files = entries(content("$path/remotecache.vdf"));
    if ($files && !grep { !$_->{remote} } @$files) { # its files lie beside it, for every prefix
      check($user, $id, !defined $owner || $cut_off || there("$cloud/unfinished/$owner-$id"));
    } elsif (!defined $owner) {
      say_("set aside the record of $id, nobody knows its prefix"); set_aside($user, $id, $path, @both);
    } else {
      put("$cloud/unfinished/$owner-$id", '') if $cut_off;
      move_record($user, $id, $path, "$cloud/kept/$owner/$user/$id") if $owner ne $own || !defined $app || $app ne $id;
    }
  }
}
if ($cut_off) { unlink "$cloud/unfinished/$owner-" or die "cannot remove the mark: $!\n" }
folder("$cloud/unfinished"); put("$cloud/now", "$own\n$prefix\n" . ($app // '') . "\n");
unless (defined $app) { put("$cloud/unfinished/$own-", ''); exit 0 }

for my $user (numbered("$cloud/kept/$own")) {
  my ($kept, $place) = ("$cloud/kept/$own/$user/$app", "$userdata/$user/$app");
  move_record($user, $app, $kept, $place) if there("$kept/remotecache.vdf") && !there("$place/remotecache.vdf"); # one that is there is newer
}
my @places = ((map { "$home/$_" } 'Documents', 'Saved Games', 'AppData/Local', 'AppData/LocalLow', 'AppData/Roaming', '.'), "$prefix/drive_c/ProgramData", $game);
check($_, $app, there("$cloud/unfinished/$own-$app"), @places) for numbered($userdata);
put("$cloud/unfinished/$own-$app", '');
