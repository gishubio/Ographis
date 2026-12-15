<!DOCTYPE qgis PUBLIC 'http://mrcc.com/qgis.dtd' 'SYSTEM'>
<qgis version="3.40.0-Bratislava" styleCategories="Symbology|Labeling" labelsEnabled="1" hasScaleBasedVisibilityFlag="0">
  <renderer-v2 type="categorizedSymbol" attr="amenity" symbollevels="0" enableorderby="0" forceraster="0">
    <categories>
      <category value="hospital" symbol="0" label="Hospital" render="true" type="string"/>
      <category value="vårdcentral" symbol="1" label="Health centre" render="true" type="string"/>
      <category value="school" symbol="2" label="School" render="true" type="string"/>
      <category value="library" symbol="3" label="Library" render="true" type="string"/>
      <category value="church" symbol="4" label="Church" render="true" type="string"/>
      <category value="" symbol="5" label="Other" render="true" type="string"/>
    </categories>
    <symbols>
      <symbol type="marker" name="0" alpha="1" clip_to_extent="1" force_rhr="0">
        <layer class="SimpleMarker" enabled="1" pass="0" locked="0">
          <Option type="Map">
            <Option name="name" value="circle" type="QString"/>
            <Option name="color" value="227,26,28,255" type="QString"/>
            <Option name="outline_color" value="255,255,255,255" type="QString"/>
            <Option name="outline_width" value="0.4" type="QString"/>
            <Option name="outline_width_unit" value="MM" type="QString"/>
            <Option name="size" value="3" type="QString"/>
            <Option name="size_unit" value="MM" type="QString"/>
          </Option>
        </layer>
      </symbol>
      <symbol type="marker" name="1" alpha="1"><layer class="SimpleMarker" enabled="1"><Option type="Map">
        <Option name="name" value="circle"/><Option name="color" value="251,154,153,255"/><Option name="outline_color" value="255,255,255,255"/><Option name="size" value="3"/>
      </Option></layer></symbol>
      <symbol type="marker" name="2" alpha="1"><layer class="SimpleMarker" enabled="1"><Option type="Map">
        <Option name="name" value="circle"/><Option name="color" value="31,120,180,255"/><Option name="outline_color" value="255,255,255,255"/><Option name="size" value="3"/>
      </Option></layer></symbol>
      <symbol type="marker" name="3" alpha="1"><layer class="SimpleMarker" enabled="1"><Option type="Map">
        <Option name="name" value="circle"/><Option name="color" value="106,61,154,255"/><Option name="outline_color" value="255,255,255,255"/><Option name="size" value="3"/>
      </Option></layer></symbol>
      <symbol type="marker" name="4" alpha="1"><layer class="SimpleMarker" enabled="1"><Option type="Map">
        <Option name="name" value="circle"/><Option name="color" value="177,89,40,255"/><Option name="outline_color" value="255,255,255,255"/><Option name="size" value="3"/>
      </Option></layer></symbol>
      <symbol type="marker" name="5" alpha="1"><layer class="SimpleMarker" enabled="1"><Option type="Map">
        <Option name="name" value="circle"/><Option name="color" value="153,153,153,255"/><Option name="outline_color" value="255,255,255,255"/><Option name="size" value="2.4"/>
      </Option></layer></symbol>
    </symbols>
  </renderer-v2>
  <labeling type="simple">
    <settings calloutType="simple">
      <text-style fieldName="name" isExpression="0" fontSize="8" fontSizeUnit="Point" fontWeight="50" textColor="50,50,50,255">
        <text-buffer bufferDraw="1" bufferSize="0.6" bufferSizeUnits="MM" bufferColor="255,255,255,255"/>
      </text-style>
      <placement placement="6"/>
      <rendering displayAll="0"/>
    </settings>
  </labeling>
</qgis>
