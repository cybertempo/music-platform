// GENERATED CODE - DO NOT MODIFY BY HAND
// coverage:ignore-file
// ignore_for_file: type=lint, type=warning, deprecated_member_use, deprecated_member_use_from_same_package
// ignore_for_file: unused_element, deprecated_member_use, deprecated_member_use_from_same_package, use_function_type_syntax_for_parameters, unnecessary_const, avoid_init_to_null, invalid_override_different_default_values_named, prefer_expression_function_bodies, annotate_overrides, invalid_annotation_target, unnecessary_question_mark

part of 'commands.dart';

// **************************************************************************
// FreezedGenerator
// **************************************************************************

// GENERATED CODE - DO NOT MODIFY BY HAND
// dart format off
T _$identity<T>(T value) => value;
/// @nodoc
mixin _$EndBehaviourDto {





@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is EndBehaviourDto);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'EndBehaviourDto()';
}


}

/// @nodoc
class $EndBehaviourDtoCopyWith<$Res>  {
$EndBehaviourDtoCopyWith(EndBehaviourDto _, $Res Function(EndBehaviourDto) __);
}


/// Adds pattern-matching-related methods to [EndBehaviourDto].
extension EndBehaviourDtoPatterns on EndBehaviourDto {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( EndBehaviourDto_Stop value)?  stop,TResult Function( EndBehaviourDto_Radio value)?  radio,TResult Function( EndBehaviourDto_Fallback value)?  fallback,required TResult orElse(),}){
final _that = this;
switch (_that) {
case EndBehaviourDto_Stop() when stop != null:
return stop(_that);case EndBehaviourDto_Radio() when radio != null:
return radio(_that);case EndBehaviourDto_Fallback() when fallback != null:
return fallback(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( EndBehaviourDto_Stop value)  stop,required TResult Function( EndBehaviourDto_Radio value)  radio,required TResult Function( EndBehaviourDto_Fallback value)  fallback,}){
final _that = this;
switch (_that) {
case EndBehaviourDto_Stop():
return stop(_that);case EndBehaviourDto_Radio():
return radio(_that);case EndBehaviourDto_Fallback():
return fallback(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( EndBehaviourDto_Stop value)?  stop,TResult? Function( EndBehaviourDto_Radio value)?  radio,TResult? Function( EndBehaviourDto_Fallback value)?  fallback,}){
final _that = this;
switch (_that) {
case EndBehaviourDto_Stop() when stop != null:
return stop(_that);case EndBehaviourDto_Radio() when radio != null:
return radio(_that);case EndBehaviourDto_Fallback() when fallback != null:
return fallback(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function()?  stop,TResult Function()?  radio,TResult Function( String field0)?  fallback,required TResult orElse(),}) {final _that = this;
switch (_that) {
case EndBehaviourDto_Stop() when stop != null:
return stop();case EndBehaviourDto_Radio() when radio != null:
return radio();case EndBehaviourDto_Fallback() when fallback != null:
return fallback(_that.field0);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function()  stop,required TResult Function()  radio,required TResult Function( String field0)  fallback,}) {final _that = this;
switch (_that) {
case EndBehaviourDto_Stop():
return stop();case EndBehaviourDto_Radio():
return radio();case EndBehaviourDto_Fallback():
return fallback(_that.field0);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function()?  stop,TResult? Function()?  radio,TResult? Function( String field0)?  fallback,}) {final _that = this;
switch (_that) {
case EndBehaviourDto_Stop() when stop != null:
return stop();case EndBehaviourDto_Radio() when radio != null:
return radio();case EndBehaviourDto_Fallback() when fallback != null:
return fallback(_that.field0);case _:
  return null;

}
}

}

/// @nodoc


class EndBehaviourDto_Stop extends EndBehaviourDto {
  const EndBehaviourDto_Stop(): super._();
  






@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is EndBehaviourDto_Stop);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'EndBehaviourDto.stop()';
}


}




/// @nodoc


class EndBehaviourDto_Radio extends EndBehaviourDto {
  const EndBehaviourDto_Radio(): super._();
  






@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is EndBehaviourDto_Radio);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'EndBehaviourDto.radio()';
}


}




/// @nodoc


class EndBehaviourDto_Fallback extends EndBehaviourDto {
  const EndBehaviourDto_Fallback(this.field0): super._();
  

 final  String field0;

/// Create a copy of EndBehaviourDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$EndBehaviourDto_FallbackCopyWith<EndBehaviourDto_Fallback> get copyWith => _$EndBehaviourDto_FallbackCopyWithImpl<EndBehaviourDto_Fallback>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is EndBehaviourDto_Fallback&&(identical(other.field0, field0) || other.field0 == field0));
}


@override
int get hashCode {
    return Object.hash(runtimeType,field0);
}

@override
String toString() {
    return 'EndBehaviourDto.fallback(field0: $field0)';
}


}

/// @nodoc
abstract mixin class $EndBehaviourDto_FallbackCopyWith<$Res> implements $EndBehaviourDtoCopyWith<$Res> {
  factory $EndBehaviourDto_FallbackCopyWith(EndBehaviourDto_Fallback value, $Res Function(EndBehaviourDto_Fallback) _then) = _$EndBehaviourDto_FallbackCopyWithImpl;
@useResult
$Res call({
 String field0
});




}
/// @nodoc
class _$EndBehaviourDto_FallbackCopyWithImpl<$Res>
    implements $EndBehaviourDto_FallbackCopyWith<$Res> {
  _$EndBehaviourDto_FallbackCopyWithImpl(this._self, this._then);

  final EndBehaviourDto_Fallback _self;
  final $Res Function(EndBehaviourDto_Fallback) _then;

/// Create a copy of EndBehaviourDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? field0 = null,}) {
  return _then(EndBehaviourDto_Fallback(
null == field0 ? _self.field0 : field0 // ignore: cast_nullable_to_non_nullable
as String,
  ));
}


}

/// @nodoc
mixin _$RepeatDto {





@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is RepeatDto);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'RepeatDto()';
}


}

/// @nodoc
class $RepeatDtoCopyWith<$Res>  {
$RepeatDtoCopyWith(RepeatDto _, $Res Function(RepeatDto) __);
}


/// Adds pattern-matching-related methods to [RepeatDto].
extension RepeatDtoPatterns on RepeatDto {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( RepeatDto_Off value)?  off,TResult Function( RepeatDto_One value)?  one,TResult Function( RepeatDto_All value)?  all,TResult Function( RepeatDto_Count value)?  count,required TResult orElse(),}){
final _that = this;
switch (_that) {
case RepeatDto_Off() when off != null:
return off(_that);case RepeatDto_One() when one != null:
return one(_that);case RepeatDto_All() when all != null:
return all(_that);case RepeatDto_Count() when count != null:
return count(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( RepeatDto_Off value)  off,required TResult Function( RepeatDto_One value)  one,required TResult Function( RepeatDto_All value)  all,required TResult Function( RepeatDto_Count value)  count,}){
final _that = this;
switch (_that) {
case RepeatDto_Off():
return off(_that);case RepeatDto_One():
return one(_that);case RepeatDto_All():
return all(_that);case RepeatDto_Count():
return count(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( RepeatDto_Off value)?  off,TResult? Function( RepeatDto_One value)?  one,TResult? Function( RepeatDto_All value)?  all,TResult? Function( RepeatDto_Count value)?  count,}){
final _that = this;
switch (_that) {
case RepeatDto_Off() when off != null:
return off(_that);case RepeatDto_One() when one != null:
return one(_that);case RepeatDto_All() when all != null:
return all(_that);case RepeatDto_Count() when count != null:
return count(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function()?  off,TResult Function()?  one,TResult Function()?  all,TResult Function( int field0)?  count,required TResult orElse(),}) {final _that = this;
switch (_that) {
case RepeatDto_Off() when off != null:
return off();case RepeatDto_One() when one != null:
return one();case RepeatDto_All() when all != null:
return all();case RepeatDto_Count() when count != null:
return count(_that.field0);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function()  off,required TResult Function()  one,required TResult Function()  all,required TResult Function( int field0)  count,}) {final _that = this;
switch (_that) {
case RepeatDto_Off():
return off();case RepeatDto_One():
return one();case RepeatDto_All():
return all();case RepeatDto_Count():
return count(_that.field0);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function()?  off,TResult? Function()?  one,TResult? Function()?  all,TResult? Function( int field0)?  count,}) {final _that = this;
switch (_that) {
case RepeatDto_Off() when off != null:
return off();case RepeatDto_One() when one != null:
return one();case RepeatDto_All() when all != null:
return all();case RepeatDto_Count() when count != null:
return count(_that.field0);case _:
  return null;

}
}

}

/// @nodoc


class RepeatDto_Off extends RepeatDto {
  const RepeatDto_Off(): super._();
  






@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is RepeatDto_Off);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'RepeatDto.off()';
}


}




/// @nodoc


class RepeatDto_One extends RepeatDto {
  const RepeatDto_One(): super._();
  






@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is RepeatDto_One);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'RepeatDto.one()';
}


}




/// @nodoc


class RepeatDto_All extends RepeatDto {
  const RepeatDto_All(): super._();
  






@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is RepeatDto_All);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'RepeatDto.all()';
}


}




/// @nodoc


class RepeatDto_Count extends RepeatDto {
  const RepeatDto_Count(this.field0): super._();
  

 final  int field0;

/// Create a copy of RepeatDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$RepeatDto_CountCopyWith<RepeatDto_Count> get copyWith => _$RepeatDto_CountCopyWithImpl<RepeatDto_Count>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is RepeatDto_Count&&(identical(other.field0, field0) || other.field0 == field0));
}


@override
int get hashCode {
    return Object.hash(runtimeType,field0);
}

@override
String toString() {
    return 'RepeatDto.count(field0: $field0)';
}


}

/// @nodoc
abstract mixin class $RepeatDto_CountCopyWith<$Res> implements $RepeatDtoCopyWith<$Res> {
  factory $RepeatDto_CountCopyWith(RepeatDto_Count value, $Res Function(RepeatDto_Count) _then) = _$RepeatDto_CountCopyWithImpl;
@useResult
$Res call({
 int field0
});




}
/// @nodoc
class _$RepeatDto_CountCopyWithImpl<$Res>
    implements $RepeatDto_CountCopyWith<$Res> {
  _$RepeatDto_CountCopyWithImpl(this._self, this._then);

  final RepeatDto_Count _self;
  final $Res Function(RepeatDto_Count) _then;

/// Create a copy of RepeatDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? field0 = null,}) {
  return _then(RepeatDto_Count(
null == field0 ? _self.field0 : field0 // ignore: cast_nullable_to_non_nullable
as int,
  ));
}


}

/// @nodoc
mixin _$SearchItemDto {





@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is SearchItemDto);
}


@override
int get hashCode => runtimeType.hashCode;

@override
String toString() {
    return 'SearchItemDto()';
}


}

/// @nodoc
class $SearchItemDtoCopyWith<$Res>  {
$SearchItemDtoCopyWith(SearchItemDto _, $Res Function(SearchItemDto) __);
}


/// Adds pattern-matching-related methods to [SearchItemDto].
extension SearchItemDtoPatterns on SearchItemDto {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>({TResult Function( SearchItemDto_Track value)?  track,TResult Function( SearchItemDto_Album value)?  album,TResult Function( SearchItemDto_Artist value)?  artist,TResult Function( SearchItemDto_Playlist value)?  playlist,required TResult orElse(),}){
final _that = this;
switch (_that) {
case SearchItemDto_Track() when track != null:
return track(_that);case SearchItemDto_Album() when album != null:
return album(_that);case SearchItemDto_Artist() when artist != null:
return artist(_that);case SearchItemDto_Playlist() when playlist != null:
return playlist(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>({required TResult Function( SearchItemDto_Track value)  track,required TResult Function( SearchItemDto_Album value)  album,required TResult Function( SearchItemDto_Artist value)  artist,required TResult Function( SearchItemDto_Playlist value)  playlist,}){
final _that = this;
switch (_that) {
case SearchItemDto_Track():
return track(_that);case SearchItemDto_Album():
return album(_that);case SearchItemDto_Artist():
return artist(_that);case SearchItemDto_Playlist():
return playlist(_that);}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>({TResult? Function( SearchItemDto_Track value)?  track,TResult? Function( SearchItemDto_Album value)?  album,TResult? Function( SearchItemDto_Artist value)?  artist,TResult? Function( SearchItemDto_Playlist value)?  playlist,}){
final _that = this;
switch (_that) {
case SearchItemDto_Track() when track != null:
return track(_that);case SearchItemDto_Album() when album != null:
return album(_that);case SearchItemDto_Artist() when artist != null:
return artist(_that);case SearchItemDto_Playlist() when playlist != null:
return playlist(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>({TResult Function( TrackDto field0)?  track,TResult Function( String id,  String title,  String artist,  int? year,  String? artworkUrl)?  album,TResult Function( String id,  String name,  String? artworkUrl)?  artist,TResult Function( String id,  String title,  String? owner,  String? artworkUrl)?  playlist,required TResult orElse(),}) {final _that = this;
switch (_that) {
case SearchItemDto_Track() when track != null:
return track(_that.field0);case SearchItemDto_Album() when album != null:
return album(_that.id,_that.title,_that.artist,_that.year,_that.artworkUrl);case SearchItemDto_Artist() when artist != null:
return artist(_that.id,_that.name,_that.artworkUrl);case SearchItemDto_Playlist() when playlist != null:
return playlist(_that.id,_that.title,_that.owner,_that.artworkUrl);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>({required TResult Function( TrackDto field0)  track,required TResult Function( String id,  String title,  String artist,  int? year,  String? artworkUrl)  album,required TResult Function( String id,  String name,  String? artworkUrl)  artist,required TResult Function( String id,  String title,  String? owner,  String? artworkUrl)  playlist,}) {final _that = this;
switch (_that) {
case SearchItemDto_Track():
return track(_that.field0);case SearchItemDto_Album():
return album(_that.id,_that.title,_that.artist,_that.year,_that.artworkUrl);case SearchItemDto_Artist():
return artist(_that.id,_that.name,_that.artworkUrl);case SearchItemDto_Playlist():
return playlist(_that.id,_that.title,_that.owner,_that.artworkUrl);}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>({TResult? Function( TrackDto field0)?  track,TResult? Function( String id,  String title,  String artist,  int? year,  String? artworkUrl)?  album,TResult? Function( String id,  String name,  String? artworkUrl)?  artist,TResult? Function( String id,  String title,  String? owner,  String? artworkUrl)?  playlist,}) {final _that = this;
switch (_that) {
case SearchItemDto_Track() when track != null:
return track(_that.field0);case SearchItemDto_Album() when album != null:
return album(_that.id,_that.title,_that.artist,_that.year,_that.artworkUrl);case SearchItemDto_Artist() when artist != null:
return artist(_that.id,_that.name,_that.artworkUrl);case SearchItemDto_Playlist() when playlist != null:
return playlist(_that.id,_that.title,_that.owner,_that.artworkUrl);case _:
  return null;

}
}

}

/// @nodoc


class SearchItemDto_Track extends SearchItemDto {
  const SearchItemDto_Track(this.field0): super._();
  

 final  TrackDto field0;

/// Create a copy of SearchItemDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$SearchItemDto_TrackCopyWith<SearchItemDto_Track> get copyWith => _$SearchItemDto_TrackCopyWithImpl<SearchItemDto_Track>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is SearchItemDto_Track&&(identical(other.field0, field0) || other.field0 == field0));
}


@override
int get hashCode {
    return Object.hash(runtimeType,field0);
}

@override
String toString() {
    return 'SearchItemDto.track(field0: $field0)';
}


}

/// @nodoc
abstract mixin class $SearchItemDto_TrackCopyWith<$Res> implements $SearchItemDtoCopyWith<$Res> {
  factory $SearchItemDto_TrackCopyWith(SearchItemDto_Track value, $Res Function(SearchItemDto_Track) _then) = _$SearchItemDto_TrackCopyWithImpl;
@useResult
$Res call({
 TrackDto field0
});




}
/// @nodoc
class _$SearchItemDto_TrackCopyWithImpl<$Res>
    implements $SearchItemDto_TrackCopyWith<$Res> {
  _$SearchItemDto_TrackCopyWithImpl(this._self, this._then);

  final SearchItemDto_Track _self;
  final $Res Function(SearchItemDto_Track) _then;

/// Create a copy of SearchItemDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? field0 = null,}) {
  return _then(SearchItemDto_Track(
null == field0 ? _self.field0 : field0 // ignore: cast_nullable_to_non_nullable
as TrackDto,
  ));
}


}

/// @nodoc


class SearchItemDto_Album extends SearchItemDto {
  const SearchItemDto_Album({required this.id, required this.title, required this.artist, this.year, this.artworkUrl}): super._();
  

 final  String id;
 final  String title;
 final  String artist;
 final  int? year;
 final  String? artworkUrl;

/// Create a copy of SearchItemDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$SearchItemDto_AlbumCopyWith<SearchItemDto_Album> get copyWith => _$SearchItemDto_AlbumCopyWithImpl<SearchItemDto_Album>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is SearchItemDto_Album&&(identical(other.id, id) || other.id == id)&&(identical(other.title, title) || other.title == title)&&(identical(other.artist, artist) || other.artist == artist)&&(identical(other.year, year) || other.year == year)&&(identical(other.artworkUrl, artworkUrl) || other.artworkUrl == artworkUrl));
}


@override
int get hashCode {
    return Object.hash(runtimeType,id,title,artist,year,artworkUrl);
}

@override
String toString() {
    return 'SearchItemDto.album(id: $id, title: $title, artist: $artist, year: $year, artworkUrl: $artworkUrl)';
}


}

/// @nodoc
abstract mixin class $SearchItemDto_AlbumCopyWith<$Res> implements $SearchItemDtoCopyWith<$Res> {
  factory $SearchItemDto_AlbumCopyWith(SearchItemDto_Album value, $Res Function(SearchItemDto_Album) _then) = _$SearchItemDto_AlbumCopyWithImpl;
@useResult
$Res call({
 String id, String title, String artist, int? year, String? artworkUrl
});




}
/// @nodoc
class _$SearchItemDto_AlbumCopyWithImpl<$Res>
    implements $SearchItemDto_AlbumCopyWith<$Res> {
  _$SearchItemDto_AlbumCopyWithImpl(this._self, this._then);

  final SearchItemDto_Album _self;
  final $Res Function(SearchItemDto_Album) _then;

/// Create a copy of SearchItemDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? id = null,Object? title = null,Object? artist = null,Object? year = freezed,Object? artworkUrl = freezed,}) {
  return _then(SearchItemDto_Album(
id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String,title: null == title ? _self.title : title // ignore: cast_nullable_to_non_nullable
as String,artist: null == artist ? _self.artist : artist // ignore: cast_nullable_to_non_nullable
as String,year: freezed == year ? _self.year : year // ignore: cast_nullable_to_non_nullable
as int?,artworkUrl: freezed == artworkUrl ? _self.artworkUrl : artworkUrl // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}


}

/// @nodoc


class SearchItemDto_Artist extends SearchItemDto {
  const SearchItemDto_Artist({required this.id, required this.name, this.artworkUrl}): super._();
  

 final  String id;
 final  String name;
 final  String? artworkUrl;

/// Create a copy of SearchItemDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$SearchItemDto_ArtistCopyWith<SearchItemDto_Artist> get copyWith => _$SearchItemDto_ArtistCopyWithImpl<SearchItemDto_Artist>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is SearchItemDto_Artist&&(identical(other.id, id) || other.id == id)&&(identical(other.name, name) || other.name == name)&&(identical(other.artworkUrl, artworkUrl) || other.artworkUrl == artworkUrl));
}


@override
int get hashCode {
    return Object.hash(runtimeType,id,name,artworkUrl);
}

@override
String toString() {
    return 'SearchItemDto.artist(id: $id, name: $name, artworkUrl: $artworkUrl)';
}


}

/// @nodoc
abstract mixin class $SearchItemDto_ArtistCopyWith<$Res> implements $SearchItemDtoCopyWith<$Res> {
  factory $SearchItemDto_ArtistCopyWith(SearchItemDto_Artist value, $Res Function(SearchItemDto_Artist) _then) = _$SearchItemDto_ArtistCopyWithImpl;
@useResult
$Res call({
 String id, String name, String? artworkUrl
});




}
/// @nodoc
class _$SearchItemDto_ArtistCopyWithImpl<$Res>
    implements $SearchItemDto_ArtistCopyWith<$Res> {
  _$SearchItemDto_ArtistCopyWithImpl(this._self, this._then);

  final SearchItemDto_Artist _self;
  final $Res Function(SearchItemDto_Artist) _then;

/// Create a copy of SearchItemDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? id = null,Object? name = null,Object? artworkUrl = freezed,}) {
  return _then(SearchItemDto_Artist(
id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String,name: null == name ? _self.name : name // ignore: cast_nullable_to_non_nullable
as String,artworkUrl: freezed == artworkUrl ? _self.artworkUrl : artworkUrl // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}


}

/// @nodoc


class SearchItemDto_Playlist extends SearchItemDto {
  const SearchItemDto_Playlist({required this.id, required this.title, this.owner, this.artworkUrl}): super._();
  

 final  String id;
 final  String title;
 final  String? owner;
 final  String? artworkUrl;

/// Create a copy of SearchItemDto
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$SearchItemDto_PlaylistCopyWith<SearchItemDto_Playlist> get copyWith => _$SearchItemDto_PlaylistCopyWithImpl<SearchItemDto_Playlist>(this, _$identity);



@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is SearchItemDto_Playlist&&(identical(other.id, id) || other.id == id)&&(identical(other.title, title) || other.title == title)&&(identical(other.owner, owner) || other.owner == owner)&&(identical(other.artworkUrl, artworkUrl) || other.artworkUrl == artworkUrl));
}


@override
int get hashCode {
    return Object.hash(runtimeType,id,title,owner,artworkUrl);
}

@override
String toString() {
    return 'SearchItemDto.playlist(id: $id, title: $title, owner: $owner, artworkUrl: $artworkUrl)';
}


}

/// @nodoc
abstract mixin class $SearchItemDto_PlaylistCopyWith<$Res> implements $SearchItemDtoCopyWith<$Res> {
  factory $SearchItemDto_PlaylistCopyWith(SearchItemDto_Playlist value, $Res Function(SearchItemDto_Playlist) _then) = _$SearchItemDto_PlaylistCopyWithImpl;
@useResult
$Res call({
 String id, String title, String? owner, String? artworkUrl
});




}
/// @nodoc
class _$SearchItemDto_PlaylistCopyWithImpl<$Res>
    implements $SearchItemDto_PlaylistCopyWith<$Res> {
  _$SearchItemDto_PlaylistCopyWithImpl(this._self, this._then);

  final SearchItemDto_Playlist _self;
  final $Res Function(SearchItemDto_Playlist) _then;

/// Create a copy of SearchItemDto
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') $Res call({Object? id = null,Object? title = null,Object? owner = freezed,Object? artworkUrl = freezed,}) {
  return _then(SearchItemDto_Playlist(
id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String,title: null == title ? _self.title : title // ignore: cast_nullable_to_non_nullable
as String,owner: freezed == owner ? _self.owner : owner // ignore: cast_nullable_to_non_nullable
as String?,artworkUrl: freezed == artworkUrl ? _self.artworkUrl : artworkUrl // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}


}

// dart format on
