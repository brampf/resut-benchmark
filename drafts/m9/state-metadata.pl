use strict;
use warnings;
use Cwd qw(realpath);
use Errno qw(ENOENT);
use File::Find qw(find);
use JSON::PP;
use Time::HiRes qw(lstat);

# An incomplete census cannot establish that the authorized boundary held.
$SIG{__WARN__} = sub { die @_ };
my $json = JSON::PP->new->canonical->ascii;
my ($operation, @args) = @ARGV;

sub canonical_directory {
    my ($path) = @_;
    die "Cannot survey noncanonical directory: $path\n"
        unless -d $path && (realpath($path) // '') eq $path;
}

sub snapshot_entry {
    my ($entries, $path, $scope) = @_;
    my @stat = lstat($path);
    die "Cannot stat $path: $!\n" unless @stat;
    $entries->{$path} //= { scope => $scope, size => $stat[7], mtime => $stat[9] };
}

sub walk {
    my ($entries, $path, $scope) = @_;
    canonical_directory($path);
    find({
        no_chdir => 1,
        wanted => sub { snapshot_entry($entries, $File::Find::name, $scope) }
    }, $path);
}

sub read_json {
    my ($path) = @_;
    open my $input, '<', $path or die "Cannot read evidence $path: $!\n";
    local $/;
    return $json->decode(<$input>);
}

if ($operation eq 'snapshot') {
    my ($library, $id, @reported) = @args;
    canonical_directory($library);
    my %entries;
    my $containers = "$library/Containers";
    my $container = "$containers/$id";
    if (lstat($containers)) {
        canonical_directory($containers);
        if (lstat($container)) {
            walk(\%entries, $container, 'container');
        } elsif ($! != ENOENT) {
            die "Cannot stat $container: $!\n";
        }
    } elsif ($! != ENOENT) {
        die "Cannot stat $containers: $!\n";
    }
    for my $path (@reported) {
        # Reject paths that would include the census itself or broad home/volume
        # roots. The reviewer supplies the specific documented directories.
        die "Expected a specific app-state directory: $path\n"
            unless $path =~ m{^/(?:[^/]+/){2}[^/]+} && index($library, "$path/") != 0
                && $library ne $path;
        # Retain deletion of a reported root as evidence during the after survey.
        if (lstat($path)) {
            walk(\%entries, $path, 'reported');
        } elsif ($! != ENOENT) {
            die "Cannot stat $path: $!\n";
        }
    }
    for my $area ('Application Support', 'Preferences', 'Caches') {
        my $root = "$library/$area";
        unless (lstat($root)) {
            next if $! == ENOENT;
            die "Cannot stat $root: $!\n";
        }
        canonical_directory($root);
        opendir my $dir, $root or die "Cannot list $root: $!\n";
        while (defined(my $name = readdir($dir))) {
            next unless index(lc($name), lc($id)) >= 0;
            snapshot_entry(\%entries, "$root/$name", 'outside');
        }
        closedir $dir or die "Cannot close $root: $!\n";
    }
    print $json->encode(\%entries), "\n";
} elsif ($operation eq 'diff') {
    my ($baseline, $after) = @args;
    my $before = read_json($baseline);
    my $later = read_json($after);
    my %paths = (%$before, %$later);
    my $outside = 0;
    for my $path (sort keys %paths) {
        my $old = $before->{$path};
        my $new = $later->{$path};
        next if $old && $new && $old->{size} == $new->{size} && $old->{mtime} == $new->{mtime};
        my $scope = ($new // $old)->{scope};
        $outside++ if $scope ne 'container';
        print $json->encode({
            path => $path, scope => $scope, outside_container => $scope ne 'container'
                ? JSON::PP::true : JSON::PP::false,
            change => !$old ? 'new' : !$new ? 'removed' : 'changed',
            before => $old, after => $new
        }), "\n";
    }
    exit 3 if $outside;
} else {
    die "Expected snapshot or diff\n";
}
